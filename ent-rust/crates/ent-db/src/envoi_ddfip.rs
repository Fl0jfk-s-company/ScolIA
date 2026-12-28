//! **Compte de résultat à la direction des finances publiques** (migration 7932 ; art. R442-18 du code de l'éducation) :
//! échéance à trois mois de la clôture et trace de l'envoi. Lecture `comptabilite.lire`, saisie `comptabilite.valider`.

use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::obligations::*;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Trois mois après la clôture ; une clôture en fin de mois donne une fin de mois (31 août : 30 novembre).
pub fn echeance(cloture: NaiveDate) -> NaiveDate {
    cloture
        .checked_add_months(Months::new(3))
        .unwrap_or(cloture)
}

impl PgEnt {
    async fn ddfip_lire(&self, etab: Uuid, exercice: Uuid) -> Result<EnvoiDdfipDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let exercice_lu: Option<(NaiveDate, bool)> = sqlx::query_as(
            "SELECT x.au, n.regime = 'prive_sous_contrat' FROM ent_cg_exercice x \
               JOIN ent_cg_entite n ON n.etablissement_id = x.etablissement_id AND n.id = x.entite_id \
              WHERE x.etablissement_id = $1 AND x.id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let envoi: Option<(NaiveDate, Option<String>)> = sqlx::query_as(
            "SELECT envoye_le, reference FROM ent_cg_envoi_ddfip WHERE etablissement_id = $1 AND exercice_id = $2 \
              ORDER BY cree_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (cloture, concerne) = exercice_lu.ok_or_else(crate::vie_scolaire::introuvable)?;
        let (envoye_le, reference) = envoi.map_or((None, None), |(d, r)| (Some(d), r));
        Ok(EnvoiDdfipDto {
            concerne,
            cloture,
            echeance: echeance(cloture),
            envoye_le,
            reference,
        })
    }

    pub async fn ddfip_envoi_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<EnvoiDdfipDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        self.ddfip_lire(etab, exercice).await
    }

    pub async fn ddfip_noter_envoi_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        b: &NoterEnvoiDdfipBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        let actuel = self.ddfip_lire(etab, exercice).await?;
        if b.envoye_le > domain_eleve::horloge::date_paris(maintenant)
            || b.envoye_le <= actuel.cloture
        {
            return Err(refus(
                "l'envoi suit la clôture de l'exercice et n'est pas à venir",
            ));
        }
        let reference = b
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty());
        if reference.is_some_and(|r| r.chars().count() > 80) {
            return Err(refus("référence : 80 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_cg_envoi_ddfip (id, etablissement_id, exercice_id, envoye_le, reference, par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(exercice)
            .bind(b.envoye_le)
            .bind(reference)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trois_mois_apres_la_cloture() {
        let d = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).expect("date");
        assert_eq!(echeance(d(2026, 8, 31)), d(2026, 11, 30));
        assert_eq!(echeance(d(2026, 12, 31)), d(2027, 3, 31));
    }
}
