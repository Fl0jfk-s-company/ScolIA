//! Socle 49 (paie), RHP-208 : formations obligatoires et recyclages. L'établissement dit ce qu'il exige et de qui ; la situation
//! de chacun se lit sur ses attestations (`ent_rh_habilitation`). Droit `rh.formation.gerer` ; chacun lit la sienne.

use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paie_rh::*;
use uuid::Uuid;

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh13a::introuvable;
use crate::paie_rh26::HABILITATIONS;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Le recyclage se prépare trois mois avant son échéance.
pub const ALERTE_MOIS: u32 = 3;

/// Échéance d'une attestation : celle qu'elle porte, sinon son obtention plus la périodicité exigée.
pub fn echeance(
    obtenue: NaiveDate,
    portee: Option<NaiveDate>,
    recyclage_mois: Option<i32>,
) -> Option<NaiveDate> {
    portee.or_else(|| {
        recyclage_mois.and_then(|m| obtenue.checked_add_months(Months::new(u32::try_from(m).ok()?)))
    })
}

pub fn statut(attestee: bool, echeance: Option<NaiveDate>, au: NaiveDate) -> &'static str {
    match (attestee, echeance) {
        (false, _) => "manquante",
        (true, Some(e)) if e < au => "expiree",
        (true, Some(e))
            if au
                .checked_add_months(Months::new(ALERTE_MOIS))
                .is_some_and(|l| e <= l) =>
        {
            "a_renouveler"
        }
        _ => "a_jour",
    }
}

type LigneSituation = (
    Uuid,
    String,
    String,
    Option<NaiveDate>,
    Option<NaiveDate>,
    Option<i32>,
);

/// Une ligne par agent concerné et par type exigé (la périodicité la plus courte l'emporte). `seul` : un compte précis.
pub(crate) async fn situations(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    seul: Option<Uuid>,
    au: NaiveDate,
) -> Result<Vec<SituationObligationDto>, EntDbError> {
    let l: Vec<LigneSituation> = sqlx::query_as(
        "WITH salaries AS ( \
             SELECT DISTINCT s.agent_id FROM ent_rh_salarie s \
               JOIN ent_rh_contrat k ON k.etablissement_id = s.etablissement_id AND k.salarie_id = s.id \
              WHERE s.etablissement_id = $1 AND k.etat IN ('signe', 'en_cours') AND k.du <= $2 \
                AND (COALESCE(k.fin_le, k.au) IS NULL OR COALESCE(k.fin_le, k.au) >= $2)), \
         concernes AS ( \
             SELECT c.agent_id, o.type_habilitation, min(o.recyclage_mois) AS recyclage \
               FROM ent_rh_formation_obligatoire o JOIN salaries c ON o.fonction_id IS NULL OR EXISTS ( \
                    SELECT 1 FROM ent_agent_fonction af WHERE af.etablissement_id = $1 AND af.agent_id = c.agent_id \
                       AND af.fonction_id = o.fonction_id AND af.annule_le IS NULL AND af.du <= $2 \
                       AND (af.au IS NULL OR af.au >= $2)) \
              WHERE o.etablissement_id = $1 GROUP BY c.agent_id, o.type_habilitation) \
         SELECT c.agent_id, btrim(coalesce(p.prenom, '') || ' ' || p.nom), c.type_habilitation, h.obtenue_le, \
                h.valide_jusqu_au, c.recyclage \
           FROM concernes c \
           JOIN ent_agent a ON a.etablissement_id = $1 AND a.id = c.agent_id \
           JOIN ent_personne p ON p.etablissement_id = $1 AND p.id = a.personne_id \
           LEFT JOIN LATERAL (SELECT obtenue_le, valide_jusqu_au FROM ent_rh_habilitation h \
                 WHERE h.etablissement_id = $1 AND h.agent_id = c.agent_id AND h.type_habilitation = c.type_habilitation \
                 ORDER BY h.obtenue_le DESC, h.cree_le DESC LIMIT 1) h ON true \
          WHERE $3::uuid IS NULL OR p.user_id = $3 \
          ORDER BY p.nom, p.prenom, c.type_habilitation",
    )
    .bind(etab)
    .bind(au)
    .bind(seul)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(agent_id, nom, type_habilitation, obtenue, portee, recyclage)| {
                let e = obtenue.and_then(|o| echeance(o, portee, recyclage));
                SituationObligationDto {
                    agent_id,
                    nom,
                    type_habilitation,
                    echeance: e,
                    statut: statut(obtenue.is_some(), e, au).to_string(),
                }
            },
        )
        .collect())
}

impl PgEnt {
    pub async fn rh_obligations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ObligationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, Option<Uuid>, Option<String>, Option<i32>)> = sqlx::query_as(
            "SELECT o.id, o.type_habilitation, o.fonction_id, f.libelle, o.recyclage_mois FROM ent_rh_formation_obligatoire o \
               LEFT JOIN ent_fonction f ON f.id = o.fonction_id \
              WHERE o.etablissement_id = $1 ORDER BY o.type_habilitation, f.libelle NULLS FIRST",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, type_habilitation, fonction_id, fonction, recyclage_mois)| ObligationDto {
                    id,
                    type_habilitation,
                    fonction_id,
                    fonction,
                    recyclage_mois,
                },
            )
            .collect())
    }

    pub async fn rh_definir_obligation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &DefinirObligationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        if !HABILITATIONS.contains(&s.type_habilitation.as_str()) {
            return Err(refus("type de formation inconnu"));
        }
        if s.recyclage_mois.is_some_and(|m| !(1..=120).contains(&m)) {
            return Err(refus("recyclage de 1 à 120 mois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(f) = s.fonction_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_fonction WHERE id = $1 AND (etablissement_id IS NULL OR etablissement_id = $2))",
            )
            .bind(f)
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_rh_formation_obligatoire (id, etablissement_id, type_habilitation, fonction_id, recyclage_mois, \
                    cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(&s.type_habilitation)
        .bind(s.fonction_id)
        .bind(s.recyclage_mois)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "cette obligation existe déjà : retirez-la avant de la redéfinir",
            ));
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "formation_obligatoire_definie",
            None,
            Some(id),
            Some(&s.type_habilitation),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn rh_retirer_obligation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        obligation: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM ent_rh_formation_obligatoire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(obligation)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "formation_obligatoire_retiree",
            None,
            Some(obligation),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Qui est à jour, qui ne l'est pas : les manquantes et les périmées d'abord.
    pub async fn rh_suivi_obligations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
    ) -> Result<Vec<SituationObligationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut l = situations(&mut tx, etab, None, au).await?;
        tx.commit().await.map_err(db)?;
        l.sort_by_key(|s| match s.statut.as_str() {
            "manquante" => 0,
            "expiree" => 1,
            "a_renouveler" => 2,
            _ => 3,
        });
        Ok(l)
    }

    /// Mes formations obligatoires.
    pub async fn rh_mes_obligations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        au: NaiveDate,
    ) -> Result<Vec<SituationObligationDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = situations(&mut tx, etab, Some(actor), au).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Enregistre une attestation (`rh.formation.gerer`), jamais la sienne.
    pub async fn rh_attester_obligation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &AttesterObligationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        if !HABILITATIONS.contains(&s.type_habilitation.as_str()) {
            return Err(refus("type de formation inconnu"));
        }
        if s.obtenue_le > domain_eleve::horloge::date_paris(maintenant) {
            return Err(refus("la date d'obtention est à venir"));
        }
        if s.valide_jusqu_au.is_some_and(|v| v < s.obtenue_le) {
            return Err(refus("la validité précède l'obtention"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(s.agent_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        // Au sens de l'individu : un second compte ou une fiche reliée ne fait pas une autre personne.
        if crate::individu::compte_est_agent(&mut tx, etab, actor, s.agent_id).await? {
            return Err(EntDbError::Forbidden);
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_habilitation (id, etablissement_id, agent_id, type_habilitation, obtenue_le, valide_jusqu_au, \
                    cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.agent_id)
        .bind(&s.type_habilitation)
        .bind(s.obtenue_le)
        .bind(s.valide_jusqu_au)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "habilitation_declaree",
            None,
            Some(id),
            Some(&s.type_habilitation),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn statut_selon_l_echeance() {
        let au = d(2026, 12, 26);
        assert_eq!(statut(false, None, au), "manquante");
        assert_eq!(statut(true, None, au), "a_jour");
        assert_eq!(statut(true, Some(d(2026, 12, 25)), au), "expiree");
        assert_eq!(statut(true, Some(d(2027, 3, 26)), au), "a_renouveler");
        assert_eq!(statut(true, Some(d(2027, 3, 27)), au), "a_jour");
        assert_eq!(echeance(d(2024, 6, 1), None, Some(24)), Some(d(2026, 6, 1)));
        assert_eq!(
            echeance(d(2024, 6, 1), Some(d(2029, 6, 1)), Some(24)),
            Some(d(2029, 6, 1))
        );
    }
}
