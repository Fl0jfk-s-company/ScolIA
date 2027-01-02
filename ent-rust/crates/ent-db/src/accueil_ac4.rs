//! Accueil, sorties et sûreté (socle 14), lot AC4 « mise en sûreté » : alerte, présents, pointage.
//!
//! * **R-AC14** une alerte (incendie, intrusion, confinement, évacuation, autre ; réelle ou **exercice**) est déclenchée et
//!   levée avec le droit `accueil.alerte` ; une seule alerte ouverte par établissement (409 sinon) ; jamais supprimée,
//!   levée une seule fois (déclencheur). Événements `accueil.alerte_declenchee` / `accueil.alerte_levee` : identifiants et
//!   codes seulement.
//! * **R-AC15** « qui est là » : élèves comptés présents ou en retard à l'appel du jour ou présents au CDI (CDI-200), internes (port de l'internat,
//!   identifiants), visiteurs et accompagnants sur site (AC0, mêmes 18 h que R-AC4). Compteurs et identifiants, **aucun nom**.
//! * **R-AC16** pointage d'un élève « en sécurité » ou « manquant » (ajout seul, dernier pointage retenu) ; « à chercher » =
//!   présents comptés pas encore en sécurité, plus les élèves pointés manquants et les internes à chercher.

use crate::accueil_as10::prevenir_personnels;
use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::accueil::*;
use serde_json::json;
use uuid::Uuid;

pub const KINDS_ALERTE: [&str; 5] = ["incendie", "intrusion", "confinement", "evacuation", "autre"];

type LigneAlerte = (Uuid, String, bool, DateTime<Utc>, Option<DateTime<Utc>>);

fn en_dto(l: LigneAlerte) -> AlerteDto {
    AlerteDto { id: l.0, kind: l.1, exercice: l.2, declenchee_le: l.3, levee_le: l.4 }
}

impl PgEnt {
    /// Déclenchement direct (page d'alerte, mobiles). Un exercice d'intrusion ou de confinement n'y passe pas : il
    /// exige les quatre préalables de sa fiche (R-AS15). Une alerte réelle n'est jamais gênée.
    pub async fn declencher_alerte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &AlerteSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<AlerteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await?;
        if b.exercice && matches!(b.kind.as_str(), "intrusion" | "confinement") {
            return Err(conflit(
                "un exercice d'intrusion ou de confinement se lance depuis sa fiche (page Exercices de sûreté), après les quatre préalables",
            ));
        }
        self.declencher_alerte_depuis_fiche(etab, actor, role, b, maintenant).await
    }

    /// Déclenche une alerte (droit `accueil.alerte`).
    pub(crate) async fn declencher_alerte_depuis_fiche(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &AlerteSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<AlerteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await?;
        if !KINDS_ALERTE.contains(&b.kind.as_str()) {
            return Err(refus("nature d'alerte inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouverte: Option<(Uuid, String, bool, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, kind, exercice, declenchee_le FROM ent_accueil_alerte \
              WHERE etablissement_id = $1 AND levee_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((exercice_id, kind, est_exercice, depuis)) = ouverte {
            // R-AS14 : un exercice en cours n'empêche jamais une alerte réelle, il s'arrête. Aucun avis « alerte levée »
            // n'est envoyé : il se confondrait avec la fin de l'alerte réelle qui commence.
            if !est_exercice || b.exercice {
                return Err(conflit("une alerte est déjà ouverte"));
            }
            sqlx::query(
                "UPDATE ent_accueil_alerte SET levee_par = $3, levee_le = $4 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(exercice_id)
            .bind(actor)
            .bind(maintenant.max(depuis))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            publier(
                &mut tx,
                etab,
                types::ACCUEIL_ALERTE_LEVEE,
                AggregateKind::Accueil,
                exercice_id,
                None,
                json!({ "kind": kind, "exercice": true }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        let id = Uuid::new_v4();
        // Deux déclenchements au même instant : le second apprend que l'alerte est déjà ouverte.
        let n = sqlx::query(
            "INSERT INTO ent_accueil_alerte (id, etablissement_id, kind, exercice, declenchee_par, declenchee_le) \
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(&b.kind)
        .bind(b.exercice)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("une alerte est déjà ouverte"));
        }
        publier(
            &mut tx,
            etab,
            types::ACCUEIL_ALERTE_DECLENCHEE,
            AggregateKind::Accueil,
            id,
            None,
            json!({ "kind": b.kind, "exercice": b.exercice }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        prevenir_personnels(&mut tx, etab, id, &b.kind, b.exercice, false, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(AlerteDto { id, kind: b.kind.clone(), exercice: b.exercice, declenchee_le: maintenant, levee_le: None })
    }

    /// Après le déclenchement : l'auteur confirme que c'est bien lui (voir `confirmer_alerte_partie`). Une alerte
    /// inconnue ou d'un autre auteur répond « introuvable ».
    #[allow(clippy::too_many_arguments)]
    pub async fn confirmer_alerte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        alerte_id: Uuid,
        saisie: Option<&str>,
        maintenant: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let le: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT declenchee_le FROM ent_accueil_alerte WHERE etablissement_id = $1 AND id = $2 AND declenchee_par = $3",
        )
        .bind(etab)
        .bind(alerte_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let Some(le) = le else { return Err(DomainError::NotFound.into()) };
        self.confirmer_alerte_partie(
            etab, actor, role, alerte_id, le, saisie, maintenant,
            "alerte_confirmee", "Alerte de mise en sûreté confirmée par son auteur",
        )
        .await
    }

    /// Lève l'alerte ouverte (droit `accueil.alerte`).
    pub async fn lever_alerte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        alerte_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<AlerteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<LigneAlerte> = sqlx::query_as(
            "SELECT id, kind, exercice, declenchee_le, levee_le FROM ent_accueil_alerte \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(alerte_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(mut l) = l else {
            return Err(DomainError::NotFound.into());
        };
        if l.4.is_some() {
            return Err(conflit("alerte déjà levée"));
        }
        let levee = maintenant.max(l.3);
        sqlx::query(
            "UPDATE ent_accueil_alerte SET levee_par = $3, levee_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(alerte_id)
        .bind(actor)
        .bind(levee)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::ACCUEIL_ALERTE_LEVEE,
            AggregateKind::Accueil,
            alerte_id,
            None,
            json!({ "kind": l.1, "exercice": l.2 }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        prevenir_personnels(&mut tx, etab, alerte_id, &l.1, l.2, true, maintenant).await?;
        tx.commit().await.map_err(db)?;
        l.4 = Some(levee);
        Ok(en_dto(l))
    }

    /// Alerte ouverte, s'il y en a une (droit `accueil.alerte`).
    pub async fn alerte_ouverte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Option<AlerteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<LigneAlerte> = sqlx::query_as(
            "SELECT id, kind, exercice, declenchee_le, levee_le FROM ent_accueil_alerte \
              WHERE etablissement_id = $1 AND levee_le IS NULL",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.map(en_dto))
    }

    /// Pointe un élève « en sécurité » ou « manquant » pendant l'alerte ouverte (droit `accueil.alerte`).
    pub async fn pointer_eleve_alerte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PointageSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await?;
        if !matches!(b.statut.as_str(), "en_securite" | "manquant") {
            return Err(refus("statut de pointage inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_accueil_alerte WHERE etablissement_id = $1 AND levee_le IS NULL",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((alerte_id,)) = a else {
            return Err(conflit("aucune alerte ouverte"));
        };
        let existe: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(b.eleve_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if existe.is_none() {
            return Err(DomainError::NotFound.into());
        }
        sqlx::query(
            "INSERT INTO ent_accueil_alerte_pointage (id, etablissement_id, alerte_id, eleve_id, statut, par, a) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(alerte_id)
        .bind(b.eleve_id)
        .bind(&b.statut)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Qui est là pendant l'alerte ouverte (droit `accueil.alerte`) : compteurs et identifiants, aucun nom.
    pub async fn presents_alerte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<PresentsAlerteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await?;
        let zones = self.presents_par_zone_ppms_a(etab, maintenant).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<LigneAlerte> = sqlx::query_as(
            "SELECT id, kind, exercice, declenchee_le, levee_le FROM ent_accueil_alerte \
              WHERE etablissement_id = $1 AND levee_le IS NULL",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(l) = l else {
            return Err(conflit("aucune alerte ouverte"));
        };
        let alerte_id = l.0;
        // CDI-200 : un élève pointé au CDI et pas reparti est sur site, même sans appel (permanence).
        let en_classe: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT li.eleve_id FROM ent_appel_ligne li \
               JOIN ent_appel a ON a.etablissement_id = li.etablissement_id AND a.id = li.appel_id \
              WHERE li.etablissement_id = $1 AND a.jour = ent_aujourdhui_etab($1, $2) \
                AND li.etat IN ('present', 'retard') \
             UNION SELECT eleve_id FROM ent_cdi_venue \
              WHERE etablissement_id = $1 AND jour = ent_aujourdhui_etab($1, $2) AND statut = 'present' ORDER BY 1",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let pointes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (eleve_id) eleve_id, statut FROM ent_accueil_alerte_pointage \
              WHERE etablissement_id = $1 AND alerte_id = $2 ORDER BY eleve_id, a DESC, cree_le DESC",
        )
        .bind(etab)
        .bind(alerte_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (visiteurs,): (i64,) = sqlx::query_as(
            "SELECT COALESCE(sum(1 + nb_accompagnants), 0)::bigint FROM ent_accueil_visite \
              WHERE etablissement_id = $1 AND depart_le IS NULL AND arrivee_le <= $2 \
                AND arrivee_le > $2 - interval '18 hours'",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let en_securite = |e: &Uuid| pointes.iter().any(|(p, s)| p == e && s == "en_securite");
        let mut a_chercher: Vec<Uuid> = en_classe.iter().map(|(e,)| *e).filter(|e| !en_securite(e)).collect();
        a_chercher.extend(pointes.iter().filter(|(_, s)| s == "manquant").map(|(e, _)| *e));
        let mut internes = 0i32;
        for z in &zones {
            internes += (z.presents.len() + z.a_chercher.len() + z.infirmerie.len()) as i32;
            a_chercher.extend(z.a_chercher.iter().copied());
        }
        a_chercher.sort();
        a_chercher.dedup();
        Ok(PresentsAlerteDto {
            produite_le: maintenant,
            alerte: en_dto(l),
            eleves_en_classe: en_classe.len() as i32,
            internes,
            visiteurs: visiteurs as i32,
            en_securite: pointes.iter().filter(|(_, s)| s == "en_securite").count() as i32,
            a_chercher,
        })
    }
}
