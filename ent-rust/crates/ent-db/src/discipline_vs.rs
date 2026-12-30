//! Signalement d'assiduité de la vie scolaire (socle 2, lot S2-4 ; VS-21, A5). Les punitions, sanctions,
//! procédures et l'effacement planifié de l'ancienne génération sont retirés avec leurs tables (socle 13, lot D14,
//! migration 2279) : la discipline vit dans la brique `ent-discipline` et les modules `discipline_d*`.

use crate::outbox::{Causalite, Publier};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable, invalide, types_vs};
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SignalementAssiduite {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub mois: NaiveDate,
    pub demi_journees: i32,
    pub seuil: i32,
    pub statut: String,
    pub dossier: serde_json::Value,
}

/// Lecture d'un signalement : le « dossier » (JSON d'échange de l'API) est reconstruit depuis les
/// colonnes, la fiche élève et `ent_signalement_assiduite_detail` (D-036 : rien n'est relu d'un JSON stocké).
const SELECT_SIGNALEMENT: &str = "SELECT s.id, s.eleve_id, s.mois, s.demi_journees, s.seuil, s.statut,
        jsonb_build_object(
            'eleve', jsonb_build_object('id', s.eleve_id, 'nom', e.nom, 'prenom', e.prenom),
            'mois', s.mois::text,
            'demi_journees_non_justifiees', s.demi_journees,
            'seuil', s.seuil,
            'demi_journees', coalesce((
                SELECT jsonb_agg(jsonb_build_object('jour', d.jour::text, 'periode', d.periode,
                                                    'minutes', d.minutes) ORDER BY d.jour, d.periode)
                  FROM ent_signalement_assiduite_detail d
                 WHERE d.etablissement_id = s.etablissement_id AND d.signalement_id = s.id), '[]'::jsonb)
        ) AS dossier
   FROM ent_signalement_assiduite s
   JOIN ent_eleve e ON e.id = s.eleve_id";

impl PgEnt {
    // -----------------------------------------------------------------------
    // Signalement d'assiduité (VS-21, A5)
    // -----------------------------------------------------------------------

    /// Prépare les signalements d'un mois : élèves dont le décompte de demi-journées
    /// non justifiées atteint le seuil. Le CPE propose (`assiduite.signaler`).
    /// Idempotent ; une proposition déjà décidée n'est pas modifiée.
    pub async fn proposer_signalements(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<Vec<SignalementAssiduite>, EntDbError> {
        self.exiger_action_etab(etablissement_id, acteur, role, Action::AssiduiteSignaler)
            .await?;
        self.preparer_signalements(etablissement_id, Some(acteur), mois)
            .await
    }

    /// Préparation commune au clic du CPE et à la tâche de nuit (`acteur` vide) : la proposition attend
    /// toujours une décision humaine, rien n'est transmis.
    pub(crate) async fn preparer_signalements(
        &self,
        etablissement_id: Uuid,
        acteur: Option<Uuid>,
        mois: NaiveDate,
    ) -> Result<Vec<SignalementAssiduite>, EntDbError> {
        let decompte = self.decompte_mensuel(etablissement_id, mois).await?;
        let (debut, suivant) = crate::assiduite::bornes_mois(mois);
        let dernier = suivant - chrono::Duration::days(1);
        let dj = self
            .demi_journees(etablissement_id, None, debut, dernier)
            .await?;
        for e in decompte.eleves.iter().filter(|e| e.seuil_atteint) {
            let detail: Vec<_> = dj
                .iter()
                .filter(|d| d.eleve_id == e.eleve_id && d.non_justifiee)
                .collect();
            let mut tx = TenantTx::begin(self.pool(), etablissement_id)
                .await
                .map_err(db)?;
            // Une proposition déjà décidée n'est pas modifiée (aucune ligne renvoyée).
            let ecrit: Option<(Uuid,)> = sqlx::query_as(
                "INSERT INTO ent_signalement_assiduite
                    (id, etablissement_id, eleve_id, mois, demi_journees, seuil, propose_par_user_id)
                 VALUES ($1,$2,$3,$4,$5,$6,$7)
                 ON CONFLICT (etablissement_id, eleve_id, mois) DO UPDATE
                    SET demi_journees = EXCLUDED.demi_journees, seuil = EXCLUDED.seuil,
                        propose_par_user_id = COALESCE(ent_signalement_assiduite.propose_par_user_id, EXCLUDED.propose_par_user_id)
                  WHERE ent_signalement_assiduite.statut = 'propose'
                 RETURNING id",
            )
            .bind(Uuid::new_v4())
            .bind(etablissement_id)
            .bind(e.eleve_id)
            .bind(debut)
            .bind(e.demi_journees_non_justifiees as i32)
            .bind(decompte.seuil_signalement)
            .bind(acteur)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some((signalement_id,)) = ecrit {
                sqlx::query(
                    "DELETE FROM ent_signalement_assiduite_detail
                      WHERE etablissement_id = $1 AND signalement_id = $2",
                )
                .bind(etablissement_id)
                .bind(signalement_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                for d in detail {
                    sqlx::query(
                        "INSERT INTO ent_signalement_assiduite_detail
                           (etablissement_id, signalement_id, jour, periode, minutes)
                         VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING",
                    )
                    .bind(etablissement_id)
                    .bind(signalement_id)
                    .bind(d.jour)
                    .bind(d.periode.as_str())
                    .bind(d.minutes as i32)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                }
            }
            tx.commit().await.map_err(db)?;
        }
        // Absences justifiées ou corrigées depuis : une proposition non décidée qui n'atteint plus le seuil disparaît,
        // sinon la direction validerait un signalement qui n'a plus lieu d'être.
        let atteints: Vec<Uuid> = decompte
            .eleves
            .iter()
            .filter(|e| e.seuil_atteint)
            .map(|e| e.eleve_id)
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_signalement_assiduite
              WHERE etablissement_id = $1 AND mois = $2 AND statut = 'propose' AND NOT (eleve_id = ANY($3))",
        )
        .bind(etablissement_id)
        .bind(debut)
        .bind(&atteints)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.signalements_du_mois(etablissement_id, debut).await
    }

    /// Tâche de fond : pour chaque établissement qui a des absences récentes, prépare les propositions de
    /// signalement du mois en cours et du mois précédent (saisies tardives). Idempotent.
    pub async fn assiduite_signalements_tache(&self) -> Result<usize, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("assiduite_signalements"),
            "SELECT DISTINCT etablissement_id FROM ent_asd_absence
              WHERE jour_fin >= (now() - interval '62 days')::date",
        )
        .await?;
        let mut total = 0;
        for (etab,) in etabs {
            let jour = self.aujourdhui_etablissement(etab).await?;
            let (debut, _) = crate::assiduite::bornes_mois(jour);
            let precedent = debut - chrono::Duration::days(1);
            for mois in [precedent, jour] {
                // Un établissement en erreur ne bloque pas les suivants.
                match self.preparer_signalements(etab, None, mois).await {
                    Ok(l) => total += l.iter().filter(|x| x.statut == "propose").count(),
                    Err(e) => {
                        tracing::warn!(error = %e, "signalements d'assiduité non préparés pour un établissement")
                    }
                }
            }
        }
        Ok(total)
    }

    pub(crate) async fn signalements_du_mois(
        &self,
        etablissement_id: Uuid,
        mois: NaiveDate,
    ) -> Result<Vec<SignalementAssiduite>, EntDbError> {
        sqlx::query_as::<_, SignalementAssiduite>(&format!(
            "{SELECT_SIGNALEMENT}
              WHERE s.etablissement_id = $1 AND s.mois = $2
              ORDER BY s.demi_journees DESC, s.eleve_id"
        ))
        .bind(etablissement_id)
        .bind(mois)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
        .await
        .map_err(db)
    }

    /// Liste (CPE, direction) des signalements d'un mois.
    pub async fn signalements_for_actor(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<Vec<SignalementAssiduite>, EntDbError> {
        self.exiger_action_etab(etablissement_id, acteur, role, Action::AssiduiteSignaler)
            .await?;
        let (debut, _) = crate::assiduite::bornes_mois(mois);
        self.signalements_du_mois(etablissement_id, debut).await
    }

    /// Décision de la direction : `valider`, `refuser` puis `emettre`
    /// (signalement envoyé à l'autorité académique). Action `discipline.gerer` :
    /// le CPE propose, la direction décide.
    pub async fn decider_signalement(
        &self,
        etablissement_id: Uuid,
        signalement_id: Uuid,
        acteur: Uuid,
        role: &str,
        action: &str,
    ) -> Result<SignalementAssiduite, EntDbError> {
        self.exiger_action_etab(etablissement_id, acteur, role, Action::DisciplineGerer)
            .await?;
        let (attendu, nouveau) = match action {
            "valider" => ("propose", "valide"),
            "refuser" => ("propose", "refuse"),
            "emettre" => ("valide", "emis"),
            _ => return Err(invalide()),
        };
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let s = sqlx::query_as::<_, SignalementAssiduite>(&format!(
            "{SELECT_SIGNALEMENT}
              WHERE s.etablissement_id = $1 AND s.id = $2 FOR UPDATE OF s"
        ))
        .bind(etablissement_id)
        .bind(signalement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if s.statut != attendu {
            return Err(EntDbError::Domain(DomainError::Conflit));
        }
        sqlx::query(
            "UPDATE ent_signalement_assiduite
                SET statut = $3, decide_par_user_id = $4, decide_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(signalement_id)
        .bind(nouveau)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if nouveau == "emis" {
            tx.publier_avec(
                MetierEventDraft {
                    etablissement_id,
                    type_name: types_vs::SIGNALEMENT_ASSIDUITE_EMIS.to_string(),
                    aggregate: AggregateKind::Absence,
                    aggregate_id: signalement_id,
                    eleve_id: Some(s.eleve_id),
                    payload: json!({
                        "mois": s.mois.to_string(),
                        "demi_journees": s.demi_journees,
                    }),
                    actor_user_id: Some(acteur.to_string()),
                },
                Causalite::default(),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(SignalementAssiduite {
            statut: nouveau.to_string(),
            ..s
        })
    }
}
