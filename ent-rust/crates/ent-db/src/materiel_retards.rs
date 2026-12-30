//! Socle 44, RSM-133 : rappel d'un prêt de matériel en retard, le lendemain puis une semaine après (S-4407).
//!
//! L'emprunteur est prévenu (et la famille pour un élève, hors personnes à ne pas solliciter), jamais un tiers :
//! le texte ne nomme ni le bien ni personne. Aucune sanction, aucun envoi le week-end ni pendant les vacances.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const KIND_RETARD: &str = "materiel.pret_en_retard";

impl PgEnt {
    pub async fn materiel_rappels_retard_au(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if crate::cdi_avis_envois::jour_sans_envoi_tx(&mut tx, etab, jour).await?
            || !crate::materiel_astreinte::reglages_de(&mut tx, etab)
                .await?
                .rappels_retard
        {
            return Ok(0);
        }
        // Prêt à une classe : c'est son responsable nommé qui est rappelé.
        type Ligne = (Uuid, NaiveDate, Option<Uuid>, Option<Uuid>);
        let prets: Vec<Ligne> = sqlx::query_as(
            "SELECT id, retour_prevu, eleve_id, COALESCE(user_id, responsable_user_id)
               FROM ent_materiel_pret
              WHERE etablissement_id = $1 AND retour_le IS NULL AND retour_prevu < $2
              ORDER BY retour_prevu, id LIMIT 2000",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (pret, prevu, eleve, adulte) in prets {
            let mut comptes: Vec<Uuid> = adulte.into_iter().collect();
            if let Some(e) = eleve {
                let compte: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
                    .bind(etab)
                    .bind(e)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                comptes.extend(compte);
                comptes.extend(
                    crate::dossier_destinataires::comptes_a_prevenir(&mut tx, etab, e, None, false)
                        .await
                        .map_err(db)?,
                );
            }
            if comptes.is_empty() {
                continue;
            }
            let palier = if (jour - prevu).num_days() >= 7 { 2 } else { 1 };
            let avis = Avis {
                etablissement_id: etab,
                kind: KIND_RETARD,
                titre: "Matériel à rendre",
                corps: "Un matériel prêté par l'établissement aurait dû être rendu. Merci de le rapporter.",
                eleve_id: eleve,
                objet_id: pret,
                cle: format!("materiel:retard:{pret}:{prevu}:{palier}"),
            };
            n += notifier_comptes(&mut tx, &avis, &comptes).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
