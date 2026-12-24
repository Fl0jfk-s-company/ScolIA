//! Accompagnateurs d'une sortie : à l'émission des ordres de mission, une absence **signalée** (à confirmer par
//! la direction, sans effet tant qu'elle ne l'est pas, R-AP46) est préparée pour chaque encadrant salarié de
//! l'établissement. Si la sortie est annulée, ou si ses dates ou ses encadrants changent, les absences pas
//! encore confirmées sont retirées puis repréparées. Une absence confirmée par une personne n'est pas touchée.

use super::*;

impl PgEnt {
    /// Prépare les absences manquantes. Ne fait jamais échouer l'émission des ordres de mission.
    pub(crate) async fn absences_mission_preparer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) {
        if let Err(e) = self.absences_mission_preparer_interne(etab, actor, role, sortie_id).await {
            tracing::warn!(sortie = %sortie_id, "absences « en mission » non préparées : {e}");
        }
    }

    async fn absences_mission_preparer_interne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) -> Result<(), EntDbError> {
        let agents: Vec<(Uuid, NaiveDate, NaiveDate, NaiveTime, NaiveTime)> = sqlx::query_as(
            "WITH f AS (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
                                        'Europe/Paris') AS z)
             SELECT ag.id, (s.debut AT TIME ZONE f.z)::date, (s.fin AT TIME ZONE f.z)::date,
                    (s.debut AT TIME ZONE f.z)::time, (s.fin AT TIME ZONE f.z)::time
               FROM f, ent_sortie s
               JOIN ent_sortie_encadrant se ON se.etablissement_id = s.etablissement_id AND se.sortie_id = s.id
               JOIN ent_agent ag ON ag.etablissement_id = se.etablissement_id AND ag.personne_id = se.personne_id
                                 AND ag.fusionne_dans_agent_id IS NULL
              WHERE s.etablissement_id = $1 AND s.id = $2 AND s.fin > now()
                AND NOT EXISTS (SELECT 1 FROM ent_absp_mission_sortie m
                                 WHERE m.etablissement_id = $1 AND m.sortie_id = $2 AND m.agent_id = ag.id)
                -- Une absence déjà connue sur la période suffit.
                AND NOT EXISTS (SELECT 1 FROM ent_absp_absence a
                                 WHERE a.etablissement_id = $1 AND a.agent_id = ag.id AND a.cause = 'rh'
                                   AND a.etat NOT IN ('annulee', 'refusee') AND a.debut < s.fin AND a.fin > s.debut)",
        )
        .bind(etab)
        .bind(sortie_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        for (agent_id, debut, fin, heure_debut, heure_fin) in agents {
            let d = self
                .signaler_absence_for_actor(
                    etab,
                    actor,
                    role,
                    &SignalerAbsenceBody {
                        agent_id,
                        debut,
                        fin,
                        heure_debut: Some(heure_debut),
                        heure_fin: Some(heure_fin),
                    },
                )
                .await?;
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            for a in &d.absences {
                sqlx::query(
                    "INSERT INTO ent_absp_mission_sortie (etablissement_id, sortie_id, agent_id, absence_id)
                     VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
                )
                .bind(etab)
                .bind(sortie_id)
                .bind(agent_id)
                .bind(a.id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(())
    }

    /// Sortie annulée : les absences préparées pour elle sont annulées (le fait reste au journal).
    pub(crate) async fn absences_mission_retirer(&self, etab: Uuid, actor: Uuid, role: &str, sortie_id: Uuid) {
        let ids: Result<Vec<Uuid>, EntDbError> = async {
            sqlx::query_scalar(
                "SELECT m.absence_id FROM ent_absp_mission_sortie m
                   JOIN ent_absp_absence a ON a.etablissement_id = m.etablissement_id AND a.id = m.absence_id
                  WHERE m.etablissement_id = $1 AND m.sortie_id = $2 AND a.etat <> 'annulee' AND a.fin > now()",
            )
            .bind(etab)
            .bind(sortie_id)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)
        }
        .await;
        match ids {
            Ok(ids) => {
                for id in ids {
                    if let Err(e) = self
                        .annuler_absence_for_actor(etab, actor, role, id, &DecisionBody::default())
                        .await
                    {
                        tracing::warn!(absence = %id, "retrait de l'absence « en mission » : {e}");
                    }
                }
            }
            Err(e) => tracing::warn!(sortie = %sortie_id, "retrait des absences « en mission » : {e}"),
        }
    }

    /// Dates ou encadrants modifiés après l'émission des ordres : les absences préparées encore « signalées » et
    /// devenues fausses sont retirées, puis repréparées. Sans ordre de mission émis, rien n'est fait. Ne fait
    /// jamais échouer la modification de la sortie.
    pub(crate) async fn absences_mission_actualiser(&self, etab: Uuid, actor: Uuid, role: &str, sortie_id: Uuid) {
        if let Err(e) = self.absences_mission_actualiser_interne(etab, actor, role, sortie_id).await {
            tracing::warn!(sortie = %sortie_id, "absences « en mission » non actualisées : {e}");
        }
    }

    async fn absences_mission_actualiser_interne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        sortie_id: Uuid,
    ) -> Result<(), EntDbError> {
        // (absence, agent, à retirer ?, auteur du signalement, son rôle)
        let liees: Vec<(Uuid, Uuid, bool, Uuid, Option<String>)> = sqlx::query_as(
            "SELECT m.absence_id, m.agent_id,
                    a.etat = 'signalee' AND (
                        a.debut <> s.debut OR a.fin <> s.fin
                        OR NOT EXISTS (SELECT 1 FROM ent_sortie_encadrant se
                                         JOIN ent_agent ag ON ag.etablissement_id = se.etablissement_id
                                                          AND ag.personne_id = se.personne_id
                                        WHERE se.etablissement_id = $1 AND se.sortie_id = $2 AND ag.id = m.agent_id)),
                    a.saisie_par_user_id,
                    (SELECT role FROM ent_membership b
                      WHERE b.etablissement_id = $1 AND b.user_id = a.saisie_par_user_id)
               FROM ent_absp_mission_sortie m
               JOIN ent_absp_absence a ON a.etablissement_id = m.etablissement_id AND a.id = m.absence_id
               JOIN ent_sortie s ON s.etablissement_id = m.etablissement_id AND s.id = m.sortie_id
              WHERE m.etablissement_id = $1 AND m.sortie_id = $2",
        )
        .bind(etab)
        .bind(sortie_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let Some(premier) = liees.first() else { return Ok(()) };
        // Le retrait est inscrit au nom de qui a modifié la sortie. La préparation, elle, est refaite au nom de
        // qui l'avait faite (le porteur n'a pas forcément ce droit).
        let (auteur, role_auteur) = match &premier.4 {
            Some(r) => (premier.3, r.clone()),
            None => (actor, role.to_string()),
        };
        for (absence, _, _, _, _) in liees.iter().filter(|l| l.2) {
            self.retirer_preparation_absence(etab, actor, role, *absence).await?;
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query("DELETE FROM ent_absp_mission_sortie WHERE etablissement_id = $1 AND absence_id = $2")
                .bind(etab)
                .bind(absence)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        self.absences_mission_preparer(etab, auteur, &role_auteur, sortie_id).await;
        Ok(())
    }
}
