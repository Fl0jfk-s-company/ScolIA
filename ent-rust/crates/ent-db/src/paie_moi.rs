//! Socle 49 (paie), lot RH-S1 : l'espace du salarié, en lecture (« mes échéances », « mes visites »).
//!
//! Le salarié est retrouvé par sa session (agent → personne → utilisateur), **jamais par un identifiant du corps**. Aucun droit
//! de gestion n'est requis : on ne lit que **ses propres** lignes. Ne sortent pas : les échéances de l'employeur (DPAE,
//! signalement DSN, DSN mensuelle), les preuves, l'avis des visites (R-RH6), les autres salariés. Les bulletins viendront du
//! coffre de documents (socle 7) quand le lot RH16 les y déposera.

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_types::paie_moi::*;
use uuid::Uuid;

/// Échéances que le salarié a le droit de voir (celles qui le concernent, pas le travail de l'employeur).
const NATURES_VISIBLES: [&str; 6] = [
    "fin_essai",
    "fin_cdd",
    "visite",
    "entretien_parcours",
    "bilan_8_ans",
    "titre_sejour",
];

const PREAVIS_JOURS: i32 = 30;

/// `depassee`, `aujourdhui`, `proche` ou `lointaine`.
pub fn niveau_salarie(jours_restants: i32) -> &'static str {
    match jours_restants {
        j if j < 0 => "depassee",
        0 => "aujourdhui",
        j if j <= PREAVIS_JOURS => "proche",
        _ => "lointaine",
    }
}

impl PgEnt {
    async fn mon_salarie(
        tx: &mut TenantTx<'static>,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let salarie: Option<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_rh_salarie s \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE s.etablissement_id = $1 AND p.user_id = $2 ORDER BY s.cree_le LIMIT 1",
        )
        .bind(etab)
        .bind(actor)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?;
        salarie.ok_or(EntDbError::Domain(DomainError::NotFound))
    }

    /// « Mes échéances » : les siennes, ouvertes, dépassées d'abord.
    pub async fn rh_mes_echeances_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<MonEcheanceDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let salarie = Self::mon_salarie(&mut tx, etab, actor).await?;
        let l: Vec<(String, NaiveDate)> = sqlx::query_as(
            "SELECT nature, date_echeance FROM ent_rh_echeance \
              WHERE etablissement_id = $1 AND salarie_id = $2 AND etat = 'ouverte' AND nature = ANY($3) \
              ORDER BY date_echeance, nature, id",
        )
        .bind(etab)
        .bind(salarie)
        .bind(&NATURES_VISIBLES[..])
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(nature, le)| {
                let jours = i32::try_from((le - jour).num_days()).unwrap_or(0);
                MonEcheanceDto {
                    nature,
                    le,
                    niveau: niveau_salarie(jours).to_string(),
                    jours_restants: jours,
                }
            })
            .collect())
    }

    /// « Mes visites » : motif, état et dates, **jamais l'avis**.
    pub async fn rh_mes_visites_a(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<MaVisiteDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let salarie = Self::mon_salarie(&mut tx, etab, actor).await?;
        let l: Vec<(String, String, Option<NaiveDate>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT motif, etat, prevue_le, realisee_le FROM ent_rh_visite \
              WHERE etablissement_id = $1 AND salarie_id = $2 AND etat <> 'annulee' \
              ORDER BY COALESCE(realisee_le, prevue_le, demandee_le, cree_le::date) DESC, id",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(motif, etat, prevue_le, realisee_le)| MaVisiteDto {
                motif,
                etat,
                prevue_le,
                realisee_le,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn niveaux() {
        assert_eq!(niveau_salarie(-1), "depassee");
        assert_eq!(niveau_salarie(0), "aujourdhui");
        assert_eq!(niveau_salarie(30), "proche");
        assert_eq!(niveau_salarie(31), "lointaine");
    }

    #[test]
    fn aucune_nature_de_l_employeur() {
        assert!(!NATURES_VISIBLES.contains(&"dpae"));
        assert!(!NATURES_VISIBLES.contains(&"signalement_dsn"));
        assert!(!NATURES_VISIBLES.contains(&"dsn_mensuelle"));
    }
}
