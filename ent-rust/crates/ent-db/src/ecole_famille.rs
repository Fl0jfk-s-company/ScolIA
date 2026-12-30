//! École (premier degré) → côté famille : à la clôture d'un appel à la demi-journée, les absences et les
//! retards entrent dans la **vie scolaire commune** (absence, épisode, avis par demi-journée, justificatif).
//! La famille passe donc par les mêmes écrans, les mêmes droits et les mêmes réglages qu'au second degré.
//! Une réouverture suivie d'une nouvelle clôture **rapproche** : ce qui a été corrigé est retiré, sans
//! rien effacer de l'historique des épisodes.

use chrono::{NaiveDate, NaiveTime};
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use domain_eleve::{plan_declarer_retard, DeclarerRetard};

use crate::ecole_e1::AppelEcole;
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::from(e)
}

/// Nature d'absence correspondant au motif codé par l'enseignant ; `None` : l'école ne sait pas encore pourquoi.
fn nature_du_motif(motif: &str) -> Option<&'static str> {
    match motif {
        "maladie" => Some("maladie_enfant"),
        "rdv_medical" => Some("rendez_vous_medical"),
        "famille" => Some("raison_familiale"),
        "transport" => Some("transport"),
        "intemperies" => Some("difficulte_communications"),
        _ => None,
    }
}

/// Bornes nominales d'une demi-journée, pour savoir si une annonce de la famille la couvre.
pub(crate) fn bornes(demi_journee: &str) -> (NaiveTime, NaiveTime) {
    let h = |h, m| NaiveTime::from_hms_opt(h, m, 0).expect("heure");
    if demi_journee == "matin" {
        (h(8, 30), h(12, 0))
    } else {
        (h(13, 30), h(17, 0))
    }
}

impl PgEnt {
    /// Répercute un appel d'école **clôturé**. Idempotent.
    pub(crate) async fn ecole_appel_repercuter_tx(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        appel: &AppelEcole,
        acteur: Uuid,
    ) -> Result<(), EntDbError> {
        let absents: Vec<Uuid> = appel
            .lignes
            .iter()
            .filter(|l| l.statut == "absent")
            .map(|l| l.eleve_id)
            .collect();
        let retards: Vec<Uuid> = appel
            .lignes
            .iter()
            .filter(|l| l.statut == "retard")
            .map(|l| l.eleve_id)
            .collect();
        self.ecole_retirer_absences_tx(tx, etab, appel, &absents, acteur)
            .await?;
        sqlx::query(
            "DELETE FROM ent_retard
              WHERE etablissement_id = $1 AND source_appel_id = $2 AND NOT (eleve_id = ANY($3))",
        )
        .bind(etab)
        .bind(appel.id)
        .bind(&retards)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for &eleve in &absents {
            self.ecole_absent_tx(tx, etab, appel, eleve, acteur).await?;
        }
        // Le motif connu de l'enseignant suit l'épisode, y compris s'il est ajouté à une nouvelle clôture : la
        // famille n'est pas relancée pour une absence déjà expliquée. La direction reste seule à la qualifier.
        for l in appel.lignes.iter().filter(|l| l.statut == "absent") {
            let Some(nature) = nature_du_motif(&l.motif) else {
                continue;
            };
            sqlx::query(
                "UPDATE ent_asd_absence a SET nature_code = $4, modifie_le = now()
                  WHERE a.etablissement_id = $1 AND a.nature_code IS NULL AND a.etat IN ('ouvert', 'a_qualifier')
                    AND a.id IN (SELECT s.absence_id FROM ent_asd_absence_seance s
                                  WHERE s.etablissement_id = $1 AND s.appel_id = $2 AND s.eleve_id = $3
                                    AND s.retiree_le IS NULL)",
            )
            .bind(etab)
            .bind(appel.id)
            .bind(l.eleve_id)
            .bind(nature)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for &eleve in &retards {
            self.ecole_retard_tx(tx, etab, appel, eleve, acteur).await?;
        }
        Ok(())
    }

    async fn ecole_absent_tx(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        appel: &AppelEcole,
        eleve: Uuid,
        acteur: Uuid,
    ) -> Result<(), EntDbError> {
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_absence_seance
              WHERE etablissement_id = $1 AND appel_id = $2 AND eleve_id = $3)",
        )
        .bind(etab)
        .bind(appel.id)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Ok(());
        }
        let acteur_texte = Some(acteur.to_string());
        let existante: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_absence
              WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'a_traiter'
                AND debut <= $3 AND fin >= $3
              ORDER BY created_at, id LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(appel.jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let absence = match existante {
            Some(a) => a,
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif, statut)
                     VALUES ($1,$2,$3,$4,$4,'appel','a_traiter')",
                )
                .bind(id)
                .bind(etab)
                .bind(eleve)
                .bind(appel.jour)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        let seance = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_absence_seance
                (id, etablissement_id, eleve_id, absence_id, jour, kind, periode, seance_ref,
                 seance_source, appel_id, source)
             VALUES ($1,$2,$3,$4,$5,'demi_journee',$6,$7,'ecole_appel',$7,'appel')",
        )
        .bind(seance)
        .bind(etab)
        .bind(eleve)
        .bind(absence)
        .bind(appel.jour)
        .bind(&appel.demi_journee)
        .bind(appel.id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (debut, fin) = bornes(&appel.demi_journee);
        let prevenue = !crate::vie_scolaire::rapprocher_seance_tx(
            tx, etab, eleve, seance, appel.jour, debut, fin,
        )
        .await?
        .is_empty();
        let mut publies = Vec::new();
        self.episode_rattacher_seance_tx(
            tx,
            etab,
            appel.id,
            appel.jour,
            eleve,
            absence,
            &acteur_texte,
            &mut publies,
        )
        .await?;
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: crate::assiduite_as5::types_as5::ABSENCE_OUVERTE.to_string(),
            aggregate: AggregateKind::Absence,
            aggregate_id: absence,
            eleve_id: Some(eleve),
            payload: json!({
                "appel_id": appel.id,
                "jour": appel.jour.to_string(),
                "source": "appel",
                "prevenue": prevenue,
            }),
            actor_user_id: acteur_texte.clone(),
        })
        .await?;
        if existante.is_none() {
            tx.publier(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::ELEVE_ABSENCE_DECLARED.to_string(),
                aggregate: AggregateKind::Absence,
                aggregate_id: absence,
                eleve_id: Some(eleve),
                payload: json!({
                    "debut": appel.jour.to_string(),
                    "fin": appel.jour.to_string(),
                    "statut": "a_traiter",
                    "source": "appel",
                    "appel_id": appel.id,
                    "prevenue": prevenue,
                    "avis_demi_journee": true,
                }),
                actor_user_id: acteur_texte,
            })
            .await?;
        }
        Ok(())
    }

    /// Les élèves marqués absents à une clôture précédente et qui ne le sont plus.
    async fn ecole_retirer_absences_tx(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        appel: &AppelEcole,
        absents: &[Uuid],
        acteur: Uuid,
    ) -> Result<(), EntDbError> {
        let corriges: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "DELETE FROM ent_absence_seance
              WHERE etablissement_id = $1 AND appel_id = $2 AND NOT (eleve_id = ANY($3))
              RETURNING eleve_id, absence_id",
        )
        .bind(etab)
        .bind(appel.id)
        .bind(absents)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (eleve, absence) in corriges {
            self.episode_retirer_appel_tx(tx, etab, appel.id, eleve, "correction", Some(acteur))
                .await?;
            // Même règle qu'au second degré : l'absence est annulée quel que soit son état (justificatif déjà
            // déposé ou tranché compris), et la tâche « justifier l'absence » de la famille se ferme.
            let annulee = sqlx::query(
                "UPDATE ent_absence SET statut = 'annulee_present'
                  WHERE etablissement_id = $1 AND id = $2 AND statut <> 'annulee_present'
                    AND NOT EXISTS (SELECT 1 FROM ent_absence_seance s
                                     WHERE s.etablissement_id = $1 AND s.absence_id = $2)",
            )
            .bind(etab)
            .bind(absence)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected()
                > 0;
            if annulee {
                tx.publier(MetierEventDraft {
                    etablissement_id: etab,
                    type_name: types::ELEVE_ABSENCE_ANNULEE_PRESENT.to_string(),
                    aggregate: AggregateKind::Absence,
                    aggregate_id: absence,
                    eleve_id: Some(eleve),
                    payload: json!({ "statut": "annulee_present", "source": "correction_appel" }),
                    actor_user_id: Some(acteur.to_string()),
                })
                .await?;
            }
            tx.publier(MetierEventDraft {
                etablissement_id: etab,
                type_name: crate::assiduite_as2::types_appel::ABSENCE_DEMENTIE.to_string(),
                aggregate: AggregateKind::Absence,
                aggregate_id: appel.id,
                eleve_id: Some(eleve),
                payload: json!({ "appel_id": appel.id, "jour": appel.jour.to_string() }),
                actor_user_id: Some(acteur.to_string()),
            })
            .await?;
        }
        Ok(())
    }

    async fn ecole_retard_tx(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        appel: &AppelEcole,
        eleve: Uuid,
        acteur: Uuid,
    ) -> Result<(), EntDbError> {
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_retard
              WHERE etablissement_id = $1 AND source_appel_id = $2 AND eleve_id = $3)",
        )
        .bind(etab)
        .bind(appel.id)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Ok(());
        }
        let jour: NaiveDate = appel.jour;
        // L'école ne fixe pas d'heure d'entrée : le retard est daté, sans durée inventée.
        let r = plan_declarer_retard(DeclarerRetard {
            etablissement_id: etab,
            eleve_id: eleve,
            jour,
            minutes: None,
            motif: None,
            source_appel_id: Some(appel.id),
            actor_user_id: Some(acteur),
        })?;
        self.retards.insert_tx(tx, &r).await?;
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: types::RETARD_DECLARE.to_string(),
            aggregate: AggregateKind::Retard,
            aggregate_id: r.id,
            eleve_id: Some(eleve),
            payload: json!({
                "jour": jour.to_string(),
                "minutes": r.minutes,
                "motif": r.motif,
                "source_appel_id": r.source_appel_id,
            }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
        Ok(())
    }
}
