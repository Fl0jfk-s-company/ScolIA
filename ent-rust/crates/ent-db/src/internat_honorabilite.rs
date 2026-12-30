//! **Honorabilité des personnels de nuit** (socle 41 ; INT-219 ; S-4111). Migration 7257.
//!
//! Donnée sensible : on n'enregistre que le **statut** de la vérification, sa **date** et son **échéance** ; jamais le
//! contenu d'un casier, ni pièce, ni commentaire. Saisie et lecture réservées à `personnels.confidentiel.gerer` ; chaque
//! lecture est journalisée. Le planificateur de nuit n'apprend qu'une chose, et seulement si la garde est activée :
//! la personne ne peut pas être planifiée.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::internat_pilotage::{HonorabiliteDto, HonorabiliteSaisieDto};
use sqlx::PgConnection;
use uuid::Uuid;

pub const STATUTS: [&str; 2] = ["valide", "non_valide"];
/// Une échéance ne dépasse pas cinq ans après la vérification.
const ECHEANCE_MAX_MOIS: u32 = 60;

pub(crate) fn a_jour(
    statut: &str,
    verifie_le: NaiveDate,
    echeance: NaiveDate,
    nuit: NaiveDate,
) -> bool {
    statut == "valide" && verifie_le <= nuit && echeance >= nuit
}

/// La dernière vérification saisie couvre-t-elle cette nuit ? (Absente : non.)
pub(crate) async fn honorabilite_a_jour_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    nuit: NaiveDate,
) -> Result<bool, EntDbError> {
    let v: Option<(String, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT statut, verifie_le, echeance FROM ( \
             SELECT statut, verifie_le, echeance, saisi_le FROM ent_internat_honorabilite \
              WHERE etablissement_id = $1 AND user_id = $2 \
             UNION ALL \
             SELECT statut, verifie_le, echeance, saisi_le FROM ent_hono_verification \
              WHERE etablissement_id = $1 AND user_id = $2) v \
          ORDER BY saisi_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(v.is_some_and(|(s, le, fin)| a_jour(&s, le, fin, nuit)))
}

impl PgEnt {
    pub async fn honorabilite_enregistrer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &HonorabiliteSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PersonnelsConfidentielGerer)
            .await?;
        if !STATUTS.contains(&s.statut.as_str()) {
            return Err(refus("statut : valide ou non_valide"));
        }
        if s.user_id == actor {
            return Err(refus("nul n'enregistre sa propre vérification"));
        }
        if s.verifie_le > domain_eleve::horloge::date_paris(maintenant)
            || s.echeance <= s.verifie_le
            || s.verifie_le
                .checked_add_months(Months::new(ECHEANCE_MAX_MOIS))
                .is_none_or(|max| s.echeance > max)
        {
            return Err(refus(
                "vérification passée ou du jour ; échéance postérieure, cinq ans au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let membre: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
            .bind(etab).bind(s.user_id).fetch_one(&mut *tx).await.map_err(db)?;
        if !membre {
            return Err(refus(
                "la vérification porte sur un personnel de l'établissement",
            ));
        }
        sqlx::query("INSERT INTO ent_internat_honorabilite (id, etablissement_id, user_id, statut, verifie_le, echeance, saisi_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4()).bind(etab).bind(s.user_id).bind(&s.statut).bind(s.verifie_le).bind(s.echeance).bind(actor)
            .execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// La vérification en vigueur de chaque personne ; la lecture est journalisée dans la même transaction.
    pub async fn honorabilite_lister_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<HonorabiliteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PersonnelsConfidentielGerer)
            .await?;
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_internat_honorabilite_lecture (id, etablissement_id, lu_par) VALUES ($1,$2,$3)")
            .bind(Uuid::new_v4()).bind(etab).bind(actor).execute(&mut *tx).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT DISTINCT ON (user_id) user_id, statut, verifie_le, echeance FROM ( \
                 SELECT user_id, statut, verifie_le, echeance, saisi_le FROM ent_internat_honorabilite WHERE etablissement_id = $1 \
                 UNION ALL \
                 SELECT user_id, statut, verifie_le, echeance, saisi_le FROM ent_hono_verification \
                  WHERE etablissement_id = $1 AND user_id IS NOT NULL) v \
              ORDER BY user_id, saisi_le DESC")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(user_id, statut, verifie_le, echeance)| {
                let a_jour = a_jour(&statut, verifie_le, echeance, jour);
                HonorabiliteDto {
                    user_id,
                    statut,
                    verifie_le,
                    echeance,
                    a_jour,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seule_une_verification_valide_et_non_echue_couvre_la_nuit() {
        let d = |j| NaiveDate::from_ymd_opt(2026, 9, j).expect("date");
        assert!(a_jour("valide", d(1), d(20), d(20)));
        assert!(!a_jour("valide", d(1), d(20), d(21)), "échue");
        assert!(!a_jour("non_valide", d(1), d(20), d(10)));
        assert!(
            !a_jour("valide", d(11), d(20), d(10)),
            "pas encore vérifiée"
        );
    }
}
