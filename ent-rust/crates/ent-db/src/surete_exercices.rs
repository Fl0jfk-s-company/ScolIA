//! Socle 14, lot AS11 « exercices de sûreté » (ACS-290 à 304).
//!
//! * **R-AS14** un exercice passe par l'alerte « exercice » : jamais confondu avec une alerte réelle, qui l'arrête.
//! * **R-AS15** l'exercice PPMS (intrusion, confinement) ne se lance pas tant que les quatre préalables ne sont pas cochés.
//! * **Qui voit quoi** : la direction (`accueil.securite.valider`) prépare et voit tout ; les porteurs de `accueil.alerte`
//!   lancent et voient les dates ; les autres personnels ne voient que les exercices lancés, **sans scénario**, pour
//!   écrire leur constat. Familles et élèves : rien.

use crate::accueil_ac4::KINDS_ALERTE;
use crate::accueil_ac5::frequence_proposee;
use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::{Action, Role};
use ent_types::accueil::AlerteSaisieDto;
use ent_types::accueil_securite::*;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    kind: String,
    scenario: String,
    observateurs: String,
    prevu_le: NaiveDate,
    forces_prevenues: bool,
    communaute_informee: bool,
    eleves_besoins_prepares: bool,
    sans_arme_factice: bool,
    familles_informees_le: Option<DateTime<Utc>>,
    transmis_le: Option<DateTime<Utc>>,
    transmis_a: Option<String>,
    annule_le: Option<DateTime<Utc>>,
    declenchee_le: Option<DateTime<Utc>>,
    levee_le: Option<DateTime<Utc>>,
    premier: Option<DateTime<Utc>>,
    dernier: Option<DateTime<Utc>>,
}

/// Les préalables ne s'imposent qu'aux exercices PPMS.
fn ppms(kind: &str) -> bool {
    matches!(kind, "intrusion" | "confinement")
}

fn etat(annule: bool, declenchee: bool, levee: bool) -> &'static str {
    match (annule, declenchee, levee) {
        (true, ..) => "annule",
        (_, false, _) => "prevu",
        (_, true, false) => "en_cours",
        (_, true, true) => "realise",
    }
}

/// Début de l'année scolaire en cours (1er septembre).
fn rentree(jour: NaiveDate) -> NaiveDate {
    let annee = if jour.month() >= 9 { jour.year() } else { jour.year() - 1 };
    NaiveDate::from_ymd_opt(annee, 9, 1).unwrap_or(jour)
}

impl PgEnt {
    /// (prépare, lance) ; refuse qui n'est pas du personnel.
    async fn exercices_droits(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(bool, bool), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Refus(RefusMetier::Interdit, "réservé aux personnels"));
        }
        let prepare = self
            .fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await
            .is_ok();
        let lance = prepare || self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await.is_ok();
        Ok((prepare, lance))
    }

    /// Liste, compteurs de l'année et droits du lecteur.
    pub async fn exercices_surete_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<ExercicesDto, EntDbError> {
        let (prepare, lance) = self.exercices_droits(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT e.id, e.kind, e.scenario, e.observateurs, e.prevu_le, e.forces_prevenues, e.communaute_informee, \
                    e.eleves_besoins_prepares, e.sans_arme_factice, e.familles_informees_le, e.transmis_le, e.transmis_a, \
                    e.annule_le, a.declenchee_le, a.levee_le, p.premier, p.dernier \
               FROM ent_surete_exercice e \
               LEFT JOIN ent_accueil_alerte a ON a.etablissement_id = e.etablissement_id AND a.id = e.alerte_id \
               LEFT JOIN LATERAL (SELECT min(a) AS premier, max(a) AS dernier FROM ent_accueil_alerte_pointage \
                    WHERE etablissement_id = e.etablissement_id AND alerte_id = e.alerte_id \
                      AND statut = 'en_securite') p ON true \
              WHERE e.etablissement_id = $1 ORDER BY e.prevu_le DESC, e.cree_le DESC LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.id).collect();
        let constats: Vec<(Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT c.exercice_id, c.texte, u.display_name, c.cree_le FROM ent_surete_constat c \
               JOIN ent_user u ON u.id = c.auteur \
              WHERE c.etablissement_id = $1 AND c.exercice_id = ANY($2) ORDER BY c.cree_le",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        // Faits : toute alerte « exercice » levée, planifiée ici ou non.
        let faits: Vec<(String, i64)> = sqlx::query_as(
            "SELECT kind, count(*) FROM ent_accueil_alerte WHERE etablissement_id = $1 AND exercice \
               AND levee_le IS NOT NULL AND (declenchee_le AT TIME ZONE ent_internat_fuseau($1))::date >= $2 \
              GROUP BY kind",
        )
        .bind(etab)
        .bind(rentree(jour))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let reglages: Vec<(String, i32)> = sqlx::query_as(
            "SELECT kind, frequence_mois FROM ent_accueil_exercice_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;

        let faits: HashMap<String, i64> = faits.into_iter().collect();
        let reglages: HashMap<String, i32> = reglages.into_iter().collect();
        let compteurs = KINDS_ALERTE
            .iter()
            .filter_map(|k| {
                let mois = reglages.get(*k).copied().unwrap_or_else(|| frequence_proposee(k));
                let attendus = if mois > 0 { i64::from((12 + mois - 1) / mois) } else { 0 };
                let faits = faits.get(*k).copied().unwrap_or(0);
                (attendus > 0 || faits > 0).then(|| CompteurExerciceDto { kind: (*k).into(), faits, attendus })
            })
            .collect();

        // « Scénario déjà utilisé » : comparé à l'exercice non annulé qui précède, de même nature.
        let norme = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let mut precedent: HashMap<String, String> = HashMap::new();
        let mut repetes = std::collections::HashSet::new();
        for l in lignes.iter().rev().filter(|l| l.annule_le.is_none()) {
            let s = norme(&l.scenario);
            if precedent.insert(l.kind.clone(), s.clone()).is_some_and(|p| p == s) {
                repetes.insert(l.id);
            }
        }

        let depuis = |d: Option<DateTime<Utc>>, x: Option<DateTime<Utc>>| {
            d.zip(x).map(|(d, x)| (x - d).num_seconds().max(0))
        };
        let exercices = lignes
            .into_iter()
            .filter(|l| lance || l.declenchee_le.is_some())
            .map(|l| ExerciceDto {
                etat: etat(l.annule_le.is_some(), l.declenchee_le.is_some(), l.levee_le.is_some()).into(),
                scenario_repete: prepare && repetes.contains(&l.id),
                chronometrage: ChronometrageDto {
                    premier_pointage: depuis(l.declenchee_le, l.premier),
                    dernier_pointage: depuis(l.declenchee_le, l.dernier),
                    levee: depuis(l.declenchee_le, l.levee_le),
                },
                constats: constats
                    .iter()
                    .filter(|c| c.0 == l.id)
                    .map(|c| ConstatDto { texte: c.1.clone(), auteur_nom: c.2.clone(), le: c.3 })
                    .collect(),
                scenario: if prepare { l.scenario } else { String::new() },
                observateurs: if prepare { l.observateurs } else { String::new() },
                prealables: PrealablesDto {
                    forces_prevenues: l.forces_prevenues,
                    communaute_informee: l.communaute_informee,
                    eleves_besoins_prepares: l.eleves_besoins_prepares,
                    sans_arme_factice: l.sans_arme_factice,
                },
                id: l.id,
                kind: l.kind,
                prevu_le: l.prevu_le,
                familles_informees_le: l.familles_informees_le,
                transmis_le: l.transmis_le,
                transmis_a: l.transmis_a,
            })
            .collect();
        Ok(ExercicesDto { exercices, compteurs, peut_preparer: prepare, peut_lancer: lance })
    }

    /// Planifie un exercice (direction).
    pub async fn exercice_surete_planifier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ExerciceSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider).await?;
        if !KINDS_ALERTE.contains(&b.kind.as_str()) {
            return Err(refus("nature d'exercice inconnue"));
        }
        let (scenario, observateurs) = (b.scenario.trim(), b.observateurs.trim());
        if !(1..=2000).contains(&scenario.chars().count()) {
            return Err(refus("décrivez le scénario (2000 caractères au plus)"));
        }
        if observateurs.chars().count() > 500 {
            return Err(refus("liste des observateurs trop longue (500 caractères au plus)"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_surete_exercice (id, etablissement_id, kind, scenario, prevu_le, observateurs, cree_par) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(&b.kind)
        .bind(scenario)
        .bind(b.prevu_le)
        .bind(observateurs)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Coche les préalables d'un exercice pas encore lancé (direction).
    pub async fn exercice_surete_prealables_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        p: &PrealablesDto,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_surete_exercice SET forces_prevenues = $3, communaute_informee = $4, \
                eleves_besoins_prepares = $5, sans_arme_factice = $6 \
              WHERE etablissement_id = $1 AND id = $2 AND alerte_id IS NULL AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(p.forces_prevenues)
        .bind(p.communaute_informee)
        .bind(p.eleves_besoins_prepares)
        .bind(p.sans_arme_factice)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(conflit("exercice introuvable, déjà lancé ou annulé"));
        }
        Ok(())
    }

    /// Lance l'exercice : déclenche l'alerte « exercice » et la relie (droit `accueil.alerte`).
    pub async fn exercice_surete_lancer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, bool, bool)> = sqlx::query_as(
            "SELECT kind, forces_prevenues AND communaute_informee AND eleves_besoins_prepares AND sans_arme_factice, \
                    alerte_id IS NULL AND annule_le IS NULL \
               FROM ent_surete_exercice WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (kind, prets, a_lancer) = l.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if !a_lancer {
            return Err(conflit("exercice déjà lancé ou annulé"));
        }
        if ppms(&kind) && !prets {
            return Err(conflit("cochez d'abord les quatre préalables de l'exercice"));
        }
        // Une seule alerte ouverte par établissement : deux lancements simultanés n'en créent qu'une.
        let alerte = self
            .declencher_alerte_depuis_fiche(etab, actor, role, &AlerteSaisieDto { kind, exercice: true }, maintenant)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_surete_exercice SET alerte_id = $3 WHERE etablissement_id = $1 AND id = $2 AND alerte_id IS NULL")
            .bind(etab)
            .bind(id)
            .bind(alerte.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Annule un exercice pas encore lancé (direction).
    pub async fn exercice_surete_annuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_surete_exercice SET annule_le = $3 \
              WHERE etablissement_id = $1 AND id = $2 AND alerte_id IS NULL AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(conflit("exercice introuvable, déjà lancé ou annulé"));
        }
        Ok(())
    }

    /// Envoie aux familles le message écrit par la direction, une seule fois par exercice.
    pub async fn exercice_surete_familles_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        message: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider).await?;
        let message = message.trim();
        if !(1..=1000).contains(&message.chars().count()) {
            return Err(refus("écrivez le message aux familles (1000 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_surete_exercice SET familles_informees_le = $3 \
              WHERE etablissement_id = $1 AND id = $2 AND familles_informees_le IS NULL AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("familles déjà informées, ou exercice annulé"));
        }
        let comptes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'parent'",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let envois = notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "accueil.exercice_familles",
                titre: "Exercice de mise en sûreté",
                corps: message,
                eleve_id: None,
                objet_id: id,
                cle: format!("accueil.exercice_familles:{id}"),
            },
            &comptes,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(envois)
    }

    /// Retour d'expérience : tout personnel, sur un exercice lancé.
    pub async fn exercice_surete_constat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        self.exercices_droits(etab, actor, role).await?;
        let texte = texte.trim();
        if !(1..=1000).contains(&texte.chars().count()) {
            return Err(refus("écrivez le constat (1000 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_surete_constat (id, etablissement_id, exercice_id, auteur, texte) \
             SELECT $1, $2, id, $4, $5 FROM ent_surete_exercice \
              WHERE etablissement_id = $2 AND id = $3 AND alerte_id IS NOT NULL",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(conflit("le constat s'écrit une fois l'exercice lancé"));
        }
        Ok(())
    }

    /// Note que le compte rendu a été transmis (DSDEN ou autre) : ScolIA n'envoie rien. Demande un compte rendu validé.
    pub async fn exercice_surete_transmettre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        destinataire: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider).await?;
        let destinataire = destinataire.trim();
        if !(1..=200).contains(&destinataire.chars().count()) {
            return Err(refus("indiquez le destinataire (200 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_surete_exercice e SET transmis_le = $3, transmis_a = $4 \
              WHERE e.etablissement_id = $1 AND e.id = $2 AND e.transmis_le IS NULL AND EXISTS ( \
                    SELECT 1 FROM ent_accueil_compte_rendu c WHERE c.etablissement_id = e.etablissement_id \
                       AND c.alerte_id = e.alerte_id AND c.valide_le IS NOT NULL)",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(destinataire)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(conflit("validez d'abord le compte rendu de l'exercice (une seule transmission notée)"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rentree_au_premier_septembre() {
        let d = |y, m, j| NaiveDate::from_ymd_opt(y, m, j).unwrap();
        assert_eq!(rentree(d(2027, 1, 1)), d(2026, 9, 1));
        assert_eq!(rentree(d(2026, 9, 1)), d(2026, 9, 1));
    }

    #[test]
    fn etats_et_prealables() {
        assert_eq!(etat(false, false, false), "prevu");
        assert_eq!(etat(false, true, false), "en_cours");
        assert_eq!(etat(false, true, true), "realise");
        assert_eq!(etat(true, false, false), "annule");
        assert!(ppms("intrusion") && ppms("confinement") && !ppms("incendie"));
    }
}
