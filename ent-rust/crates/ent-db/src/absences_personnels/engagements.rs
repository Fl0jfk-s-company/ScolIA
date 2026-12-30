//! Socle 15 : ce qu'une absence touche **en dehors des cours** (rencontres avec les familles, rendez-vous,
//! surveillances d'examen). Tout est relu chez le propriétaire à chaque appel ; rien n'est annulé ni envoyé
//! d'office : une personne choisit, dans l'écran du propriétaire, ou marque l'engagement « maintenu ».
//! Aucune identité de famille ni d'élève, aucun motif (R-AP2).

use super::*;

/// Ce qu'on propose de faire, par genre d'engagement.
pub fn proposition(genre: &str) -> &'static str {
    match genre {
        "surveillance" => "Remplacer la personne",
        "rendez_vous" => "Reporter le rendez-vous",
        _ => "Reporter ou annuler les créneaux",
    }
}

impl PgEnt {
    /// Engagements touchés. Mêmes droits de lecture que l'impact en cours (l'agent, l'organisation).
    pub async fn engagements_absence_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        absence_id: Uuid,
    ) -> Result<Vec<EngagementTouche>, EntDbError> {
        // Refuse (« introuvable ») tout profil qui ne voit pas l'impact de cette absence.
        self.impact_absence_for_actor(etab, actor, role, absence_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(String, Uuid, String, DateTime<Utc>, DateTime<Utc>, bool)> = sqlx::query_as(
            "WITH agent AS (
                SELECT p.user_id FROM ent_absp_absence a
                  JOIN ent_agent ag ON ag.etablissement_id = a.etablissement_id AND ag.id = a.agent_id
                  JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
                 WHERE a.etablissement_id = $1 AND a.id = $2 AND a.etat NOT IN ('annulee', 'signalee')
             ), plages AS (
                SELECT debut, fin FROM ent_absp_plage
                 WHERE etablissement_id = $1 AND absence_id = $2 AND retiree_le IS NULL
             ), trouves AS (
                SELECT 'rencontre' AS genre, r.id AS reference_id,
                       r.titre || ' · ' || count(*) FILTER (WHERE c.statut = 'reserve') || ' réservation(s)' AS libelle,
                       min(c.debut) AS debut, max(c.fin) AS fin
                  FROM agent, ent_creneau_rdv c
                  JOIN ent_rencontre r ON r.etablissement_id = c.etablissement_id AND r.id = c.rencontre_id
                 WHERE c.etablissement_id = $1 AND c.enseignant_user_id = agent.user_id AND r.statut <> 'close'
                   AND EXISTS (SELECT 1 FROM plages p WHERE p.debut < c.fin AND p.fin > c.debut)
                 GROUP BY r.id, r.titre
                UNION ALL
                SELECT 'rendez_vous', d.id,
                       CASE WHEN d.restreint THEN 'Rendez-vous' ELSE 'Rendez-vous avec une famille' END,
                       d.debut, d.fin
                  FROM agent, ent_agenda_rdv d
                 WHERE d.etablissement_id = $1 AND d.hote_user_id = agent.user_id AND d.statut = 'confirme'
                   AND EXISTS (SELECT 1 FROM plages p WHERE p.debut < d.fin AND p.fin > d.debut)
                UNION ALL
                SELECT 'surveillance', x.id, 'Surveillance : ' || e.libelle, e.debut, s.fin_prevue
                  FROM agent, ent_exa_surveillance x
                  JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
                  JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
                                        AND e.etat = 'prevue'
                 WHERE x.etablissement_id = $1 AND x.user_id = agent.user_id
                   AND EXISTS (SELECT 1 FROM plages p WHERE p.debut < s.fin_prevue AND p.fin > e.debut)
             )
             SELECT t.genre, t.reference_id, t.libelle, t.debut, t.fin,
                    EXISTS (SELECT 1 FROM ent_absp_engagement_maintenu m
                             WHERE m.etablissement_id = $1 AND m.absence_id = $2
                               AND m.genre = t.genre AND m.reference_id = t.reference_id)
               FROM trouves t ORDER BY t.debut, t.genre, t.reference_id LIMIT 200",
        )
        .bind(etab)
        .bind(absence_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(genre, reference_id, libelle, debut, fin, maintenu)| EngagementTouche {
                    proposition: proposition(&genre).to_string(),
                    genre,
                    reference_id,
                    libelle,
                    debut,
                    fin,
                    maintenu,
                },
            )
            .collect())
    }

    /// « Maintenu » (le professeur vient quand même) ou retour en arrière. Réservé à l'organisation et aux
    /// valideurs ; l'absent ne décide pas lui-même.
    pub async fn maintenir_engagement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        absence_id: Uuid,
        corps: &MaintenirEngagementBody,
    ) -> Result<Vec<EngagementTouche>, EntDbError> {
        if !(self
            .a_droit_abs(etab, actor, role, Action::PersonnelsAbsencesValider)
            .await?
            || self
                .a_droit_abs(etab, actor, role, Action::EdtGerer)
                .await?)
        {
            return Err(EntDbError::Forbidden);
        }
        let connus = self
            .engagements_absence_for_actor(etab, actor, role, absence_id)
            .await?;
        if !connus
            .iter()
            .any(|e| e.genre == corps.genre && e.reference_id == corps.reference_id)
        {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = if corps.maintenu {
            "INSERT INTO ent_absp_engagement_maintenu
                (etablissement_id, absence_id, genre, reference_id, marque_par_user_id)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM ent_absp_engagement_maintenu
              WHERE etablissement_id = $1 AND absence_id = $2 AND genre = $3 AND reference_id = $4
                AND $5::uuid IS NOT NULL"
        };
        sqlx::query(sql)
            .bind(etab)
            .bind(absence_id)
            .bind(&corps.genre)
            .bind(corps.reference_id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.engagements_absence_for_actor(etab, actor, role, absence_id)
            .await
    }
}
