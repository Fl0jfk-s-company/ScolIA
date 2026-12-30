//! **Fin d'activité** (socle 43 ; R-PS18) : départ marqué (seul, car, internat), élèves non récupérés signalés après la
//! fin de la séance, absents d'un appel signalés à la vie scolaire (PSC-147).
//!
//! « Départ seul » n'est accepté que pour un élève majeur ou couvert par l'autorisation « sortie libre » (socle 18).

use crate::accords::{DemandeVerification, Sujet};
use crate::dossier_personnes::aujourdhui_tx;
use crate::internat_sorties::avis::comptes_avec_action_tx;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::{Causalite, Consommateur, EvenementDistribue, FutureTraitement};
use crate::periscolaire::{activite_tx, journal_tx};
use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::periscolaire::{DepartBody, ReglageFinDto};
use sqlx::PgConnection;
use std::sync::Arc;
use uuid::Uuid;

const DELAI_DEFAUT: i16 = 15;
/// Natures d'activité où un élève est confié à l'établissement jusqu'à sa reprise.
const NATURES_GARDE: [&str; 3] = ["etude", "garderie", "accompagnement"];

async fn delai_tx(conn: &mut PgConnection, etab: Uuid) -> Result<i16, EntDbError> {
    Ok(sqlx::query_scalar(
        "SELECT delai_non_recuperes_min FROM ent_per_reglage_garde WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .unwrap_or(DELAI_DEFAUT))
}

impl PgEnt {
    /// PSC-151 : marque qu'un élève est parti sans être remis à un adulte (seul, car, internat). Figé, une fois par séance.
    pub async fn marquer_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
        b: &DepartBody,
    ) -> Result<(), EntDbError> {
        if !["seul", "car", "internat"].contains(&b.mode.as_str()) {
            return Err(invalide("Mode de départ inconnu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite_id, etat, jour_seance): (Uuid, String, chrono::NaiveDate) =
            sqlx::query_as("SELECT activite_id, etat, jour FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab).bind(seance_id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let a = activite_tx(&mut tx, etab, activite_id, false).await?;
        self.exiger_responsable_ou_gestion(&mut tx, etab, actor, role, &a, Some(seance_id))
            .await?;
        if etat == "annulee" {
            return Err(conflit("Cette séance est annulée."));
        }
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        if jour_seance != jour {
            return Err(conflit("Le départ se marque le jour de la séance."));
        }
        let inscrit: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3 AND etat = 'inscrit')
                 OR EXISTS (SELECT 1 FROM ent_per_ponctuel WHERE etablissement_id = $1 AND seance_id = $4 AND eleve_id = $3 AND sens = 'present' AND annule_le IS NULL)",
        )
        .bind(etab).bind(activite_id).bind(b.eleve_id).bind(seance_id).fetch_one(&mut *tx).await.map_err(db)?;
        if !inscrit {
            return Err(invalide("Cet élève n'est pas attendu à cette séance."));
        }
        if b.mode == "seul" {
            let majeur: bool = sqlx::query_scalar("SELECT ent_internat_eleve_majeur($1, $2, $3)")
                .bind(etab)
                .bind(b.eleve_id)
                .bind(jour)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if !majeur {
                let demande = DemandeVerification {
                    objet_code: "sortie_seul".into(),
                    usage_code: "sortie_libre".into(),
                    sujets: vec![Sujet::Eleve(b.eleve_id)],
                    jour: Some(jour),
                };
                let autorise = self
                    .verifier_interne(&mut tx, etab, &demande)
                    .await?
                    .iter()
                    .any(|v| v.verdict.code() == "autorise");
                if !autorise {
                    return Err(conflit("Pas d'autorisation de partir seul pour cet élève : remettez-le à une personne habilitée."));
                }
            }
        }
        sqlx::query(
            "INSERT INTO ent_per_depart (id, etablissement_id, seance_id, eleve_id, mode, marque_par) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4()).bind(etab).bind(seance_id).bind(b.eleve_id).bind(&b.mode).bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.is_unique_violation() => conflit("Le départ de cet élève est déjà marqué."),
            e => ecriture(e),
        })?;
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "activite_depart",
            "Départ d'un élève en fin d'activité",
            serde_json::json!({ "seance_id": seance_id, "mode": b.mode }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn reglage_fin_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ReglageFinDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = delai_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(ReglageFinDto {
            delai_non_recuperes_min: d,
        })
    }

    pub async fn definir_reglage_fin_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReglageFinDto,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        if !(0..=120).contains(&b.delai_non_recuperes_min) {
            return Err(invalide("Le délai va de 0 à 120 minutes."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_per_reglage_garde (etablissement_id, delai_non_recuperes_min, modifie_par) VALUES ($1,$2,$3) \
             ON CONFLICT (etablissement_id) DO UPDATE SET delai_non_recuperes_min = EXCLUDED.delai_non_recuperes_min, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab).bind(b.delai_non_recuperes_min).bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PSC-155 / 259 (tâche) : séances de garde du jour dont la fin est passée de plus du délai, avec des élèves
    /// présents ni remis ni partis : alerte (une par séance) à la gestion du périscolaire. Renvoie le nombre d'alertes.
    pub async fn signaler_non_recuperes_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let delai = delai_tx(&mut tx, etab).await?;
        let natures: Vec<String> = NATURES_GARDE.iter().map(|s| s.to_string()).collect();
        let l: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT s.id, count(e.eleve_id)
               FROM ent_per_seance s
               JOIN ent_per_activite a ON a.etablissement_id = s.etablissement_id AND a.id = s.activite_id AND a.nature = ANY($2)
               JOIN LATERAL (
                    SELECT pr.eleve_id FROM ent_per_presence pr
                     WHERE pr.etablissement_id = s.etablissement_id AND pr.seance_id = s.id AND pr.statut = 'present'
                    UNION
                    SELECT al.eleve_id FROM ent_appel ap JOIN ent_appel_ligne al ON al.etablissement_id = ap.etablissement_id AND al.appel_id = ap.id
                     WHERE ap.etablissement_id = s.etablissement_id AND ap.id = s.appel_id AND ap.etat = 'valide' AND al.etat IN ('present', 'retard', 'present_dispense')
               ) e ON true
              WHERE s.etablissement_id = $1 AND s.etat <> 'annulee'
                AND s.jour = ($3::timestamptz AT TIME ZONE ent_internat_fuseau($1))::date
                AND ((s.jour + a.heure_fin) AT TIME ZONE ent_internat_fuseau($1)) + make_interval(mins => $4) <= $3
                AND NOT EXISTS (SELECT 1 FROM ent_per_remise r WHERE r.etablissement_id = s.etablissement_id AND r.seance_id = s.id AND r.eleve_id = e.eleve_id)
                AND NOT EXISTS (SELECT 1 FROM ent_per_depart d WHERE d.etablissement_id = s.etablissement_id AND d.seance_id = s.id AND d.eleve_id = e.eleve_id)
                AND NOT EXISTS (SELECT 1 FROM ent_per_non_recupere n WHERE n.etablissement_id = s.etablissement_id AND n.seance_id = s.id)
              GROUP BY s.id",
        )
        .bind(etab).bind(&natures).bind(maintenant).bind(i32::from(delai))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut emis = 0;
        for (seance, nb) in l {
            let id: Option<Uuid> = sqlx::query_scalar(
                "INSERT INTO ent_per_non_recupere (id, etablissement_id, seance_id, nb, emis_le) VALUES ($1,$2,$3,$4,$5) \
                 ON CONFLICT (etablissement_id, seance_id) DO NOTHING RETURNING id",
            )
            .bind(Uuid::new_v4()).bind(etab).bind(seance).bind(i16::try_from(nb).unwrap_or(i16::MAX)).bind(maintenant)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let Some(id) = id else { continue };
            crate::finances::publier(
                &mut tx,
                etab,
                types::PERISCOLAIRE_NON_RECUPERES,
                AggregateKind::Periscolaire,
                id,
                None,
                serde_json::json!({ "seance_id": seance, "nb": nb }),
                None,
                Causalite::default(),
            )
            .await?;
            emis += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(emis)
    }

    /// La veille des non récupérés, tous établissements (chaque minute).
    pub async fn periscolaire_veille_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("periscolaire_non_recuperes"),
        )
        .await
        .map_err(db)?
        {
            if let Err(e) = self.periscolaire_clore_departs_for_etab(etab).await {
                tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "clôture des départs non faite pour un établissement");
            }
            match self.signaler_non_recuperes_a(etab, Utc::now()).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "veille des non récupérés non faite pour un établissement")
                }
            }
        }
        Ok(total)
    }
}

pub const CONSOMMATEUR_PERISCOLAIRE_SUITES: &str = "ps2.periscolaire_suites";

const TYPES: &[&str] = &[
    types::PERISCOLAIRE_NON_RECUPERES,
    types::ACTIVITE_APPEL_CLOTURE,
];

async fn traiter(conn: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), EntDbError> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    let maintenant = Utc::now();
    if e.created_at < maintenant - chrono::Duration::hours(24) {
        return Ok(());
    }
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let nb = e
        .payload
        .get(if e.type_name == types::ACTIVITE_APPEL_CLOTURE {
            "absents"
        } else {
            "nb"
        })
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    if nb == 0 {
        return Ok(());
    }
    let (nature, titre, corps) = if e.type_name == types::PERISCOLAIRE_NON_RECUPERES {
        (
            "periscolaire_non_recuperes",
            "Élèves non récupérés",
            format!("{nb} élève(s) présent(s) à une activité terminée ne sont ni remis ni partis : ouvrez « Hors cours ce soir »."),
        )
    } else {
        (
            "periscolaire_ecart",
            "Absents à une activité",
            format!("{nb} élève(s) attendu(s) absent(s) à l'appel d'une activité : contactez les familles si l'absence n'est pas expliquée."),
        )
    };
    let auteur: Option<Uuid> = e.actor_user_id.as_deref().and_then(|a| a.parse().ok());
    for u in comptes_avec_action_tx(conn, etab, Action::PeriscolaireGerer).await? {
        if Some(u) == auteur {
            continue;
        }
        notifier_personne(
            &mut *conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: u,
                kind: nature,
                titre,
                corps: &corps,
                eleve_id: None,
                notification_id: None,
                source_type: "evenement",
                source_id: e.id,
                cle_dedup: format!("periscolaire:{}:{nature}", e.id),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            e.id,
            maintenant,
        )
        .await?;
    }
    Ok(())
}

struct Suites;

impl Consommateur for Suites {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_PERISCOLAIRE_SUITES
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move { traiter(tx, evt).await.map_err(|e| e.to_string()) })
    }
}

pub(crate) fn consommateur_periscolaire() -> Arc<dyn Consommateur> {
    Arc::new(Suites)
}
