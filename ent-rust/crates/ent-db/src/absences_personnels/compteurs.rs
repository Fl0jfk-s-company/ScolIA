//! R-AP53 : compteurs annuels à plafond par nature. Un dépassement demande une décision, il ne bloque rien.
//! Décompte : jours du lundi au vendredi touchés par les absences de la nature ; une absence d'au plus quatre
//! heures dans une seule journée compte une demi-journée.

use ent_auth::Action;
use ent_types::absences_personnels::{CompteurAbsenceDto, CompteurRegleDto, DefinirCompteurBody};
use uuid::Uuid;

use super::*;

const PERIODES: [&str; 3] = ["annee_scolaire", "annee_civile", "glissante_12_mois"];

/// Décompte d'une absence, en jours.
const DECOMPTE: &str = "CASE
    WHEN (x.debut AT TIME ZONE f.tz)::date = ((x.fin - interval '1 second') AT TIME ZONE f.tz)::date
         AND x.fin - x.debut <= interval '4 hours'
      THEN CASE WHEN extract(isodow FROM (x.debut AT TIME ZONE f.tz)) <= 5 THEN 0.5 ELSE 0 END
    ELSE (SELECT count(*)::numeric FROM generate_series(
             (x.debut AT TIME ZONE f.tz)::date,
             ((x.fin - interval '1 second') AT TIME ZONE f.tz)::date, interval '1 day') j
           WHERE extract(isodow FROM j) <= 5)
  END";

impl PgEnt {
    /// Plafonds réglés par l'établissement.
    pub async fn compteurs_regles_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CompteurRegleDto>, EntDbError> {
        self.exiger_personnel_abs(role).await?;
        if !(self
            .a_droit_abs(etab, actor, role, Action::PersonnelsAbsencesParametrer)
            .await?
            || self.peut_lire_organisation(etab, actor, role).await?)
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String, f64, String)> = sqlx::query_as(
            "SELECT n.code, n.libelle_agent, r.plafond_jours::float8, r.periode
               FROM ent_absp_compteur_regle r JOIN ent_absp_nature n ON n.id = r.nature_id
              WHERE r.etablissement_id = $1 ORDER BY n.libelle_agent",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(nature_code, nature_libelle, plafond_jours, periode)| CompteurRegleDto {
                    nature_code,
                    nature_libelle,
                    plafond_jours,
                    periode,
                },
            )
            .collect())
    }

    /// Pose, change ou retire (`plafond_jours` absent) le plafond d'une nature.
    pub async fn definir_compteur_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nature_code: &str,
        body: &DefinirCompteurBody,
    ) -> Result<(), EntDbError> {
        self.exiger_personnel_abs(role).await?;
        if !self
            .a_droit_abs(etab, actor, role, Action::PersonnelsAbsencesParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nature = nature_par_code(&mut tx, etab, nature_code)
            .await?
            .ok_or_else(|| invalide("Nature inconnue ou désactivée."))?;
        match body.plafond_jours {
            None => {
                sqlx::query("DELETE FROM ent_absp_compteur_regle WHERE etablissement_id = $1 AND nature_id = $2")
                    .bind(etab)
                    .bind(nature.id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            Some(p) => {
                if !(0.5..=366.0).contains(&p) || !PERIODES.contains(&body.periode.as_str()) {
                    return Err(invalide(
                        "Le plafond va d'une demi-journée à 366 jours, sur une période connue.",
                    ));
                }
                sqlx::query(
                    "INSERT INTO ent_absp_compteur_regle (etablissement_id, nature_id, plafond_jours, periode, modifie_par_user_id)
                     VALUES ($1,$2,$3::float8::numeric,$4,$5)
                     ON CONFLICT (etablissement_id, nature_id) DO UPDATE SET plafond_jours = excluded.plafond_jours,
                            periode = excluded.periode, modifie_le = now(), modifie_par_user_id = excluded.modifie_par_user_id",
                )
                .bind(etab)
                .bind(nature.id)
                .bind(p)
                .bind(&body.periode)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Compteur de la nature d'une absence, pour qui peut lire cette nature. `None` : pas de plafond réglé.
    pub async fn compteur_absence_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Option<CompteurAbsenceDto>, EntDbError> {
        let vue = self.absence_for_actor(etab, actor, role, id).await?;
        // La nature masquée à l'appelant masque aussi le compteur.
        if vue.nature_code.is_none() {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "WITH f AS (SELECT coalesce((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
                                        'Europe/Paris') AS tz),
             cible AS (
               SELECT a.agent_id, a.nature_id, r.plafond_jours, r.periode, (a.debut AT TIME ZONE f.tz)::date AS jour
                 FROM ent_absp_absence a
                 JOIN ent_absp_compteur_regle r ON r.etablissement_id = a.etablissement_id AND r.nature_id = a.nature_id
                 CROSS JOIN f
                WHERE a.etablissement_id = $1 AND a.id = $2),
             borne AS (
               SELECT cible.*, CASE periode
                        WHEN 'annee_civile' THEN make_date(extract(year FROM jour)::int, 1, 1)
                        WHEN 'annee_scolaire' THEN make_date(extract(year FROM jour)::int
                                 - CASE WHEN extract(month FROM jour) < 9 THEN 1 ELSE 0 END, 9, 1)
                        ELSE (jour - interval '12 months' + interval '1 day')::date END AS du,
                      CASE periode
                        WHEN 'annee_civile' THEN make_date(extract(year FROM jour)::int, 12, 31)
                        WHEN 'annee_scolaire' THEN make_date(extract(year FROM jour)::int
                                 + CASE WHEN extract(month FROM jour) < 9 THEN 0 ELSE 1 END, 8, 31)
                        ELSE jour END AS au
                 FROM cible)
             SELECT b.plafond_jours::float8, b.periode,
                    coalesce(sum({DECOMPTE}), 0)::float8
               FROM borne b CROSS JOIN f
               LEFT JOIN ent_absp_absence x ON x.etablissement_id = $1 AND x.agent_id = b.agent_id
                    AND x.nature_id = b.nature_id AND x.etat NOT IN ('signalee', 'annulee', 'refusee')
                    AND (x.debut AT TIME ZONE f.tz)::date BETWEEN b.du AND b.au
              GROUP BY b.plafond_jours, b.periode"
        );
        let ligne: Option<(f64, String, f64)> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        Ok(ligne.map(
            |(plafond_jours, periode, jours_decomptes)| CompteurAbsenceDto {
                plafond_jours,
                periode,
                jours_decomptes,
                depasse: jours_decomptes > plafond_jours,
            },
        ))
    }
}
