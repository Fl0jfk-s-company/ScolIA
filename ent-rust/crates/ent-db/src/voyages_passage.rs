//! Socle 42 : rappels de l'organisateur et relances d'autorisation lancés par le passage planifié
//! (`passages_quotidiens.rs`).
//!
//! **Jamais de rattrapage en masse** : au premier démarrage (ou après une longue panne), une échéance
//! dépassée de plus de [`TOLERANCE_JOURS`] jours est enregistrée comme traitée, sans rien envoyer. Les
//! passages déclenchés à la main gardent leur comportement.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages_budget::rappels_dus;
use crate::voyages_exigences::SEUILS;

/// Retard maximal (en jours) d'une échéance pour qu'elle soit encore envoyée.
pub const TOLERANCE_JOURS: i64 = 2;

/// Échéance, en jours avant le départ, d'un code de rappel.
fn echeance_rappel(code: &str) -> i64 {
    match code {
        "reunion_parents" => 30,
        "dossier_bloque" => 14,
        "effectif" => 7,
        "liste_car" => 4,
        _ => 0,
    }
}

impl PgEnt {
    /// Passage planifié d'un établissement. Retourne le nombre de rappels publiés et de comptes relancés.
    pub async fn voyages_rappels_et_relances_planifies(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        self.voyages_echeances_anciennes_omettre(etab, maintenant)
            .await?;
        let rappels = if self.voyages_rappels_auto(etab).await? {
            self.voyages_rappels_traiter(etab, maintenant).await?
        } else {
            0
        };
        // Coupées par l'établissement : rien ne part seul (la relance à la main reste possible).
        let relances = if self.voyages_relances_auto(etab).await? {
            self.voyages_relances_traiter(etab).await?
        } else {
            0
        };
        Ok(rappels + relances)
    }

    /// Rappels à l'organisateur : envoyés sauf si l'établissement les a coupés (`voyages.rappels_organisateur_auto`).
    async fn voyages_rappels_auto(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = crate::structure_etab::structure::booleen(
            &mut t,
            etab,
            "voyages.rappels_organisateur_auto",
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    pub(crate) async fn voyages_relances_auto(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = crate::structure_etab::structure::parametre(
            &mut t,
            etab,
            "voyages.relances_familles_automatiques",
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(v.as_bool().unwrap_or(true))
    }

    async fn voyages_echeances_anciennes_omettre(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sorties: Vec<(Uuid, String, String, bool, bool, i32)> = sqlx::query_as(
            "SELECT id, etat, forme, besoin_car, (liste_confirmee_le IS NOT NULL),
                    ((debut AT TIME ZONE 'Europe/Paris')::date - ($2::timestamptz AT TIME ZONE 'Europe/Paris')::date)
               FROM ent_sortie WHERE etablissement_id = $1",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        for (id, etat, forme, car, liste, jours) in sorties {
            let jours = i64::from(jours);
            for r in rappels_dus(jours, &etat, &forme, car, liste) {
                if echeance_rappel(r.code) - jours <= TOLERANCE_JOURS {
                    continue;
                }
                sqlx::query(
                    "INSERT INTO ent_sortie_rappel (id, etablissement_id, sortie_id, code, jour, jours_avant)
                     VALUES ($1, $2, $3, $4, ($5::timestamptz AT TIME ZONE 'Europe/Paris')::date, $6)
                     ON CONFLICT (sortie_id, code) DO NOTHING",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(r.code)
                .bind(maintenant)
                .bind(jours as i32)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            }
        }
        // Relances : seules les campagnes ouvertes, avec le jour de l'établissement (comme le traitement).
        let campagnes: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT s.id, ((s.debut AT TIME ZONE 'Europe/Paris')::date - ent_aujourdhui_etab($1))::bigint
               FROM ent_sortie s JOIN ent_sortie_campagne c ON c.etablissement_id = s.etablissement_id AND c.sortie_id = s.id
              WHERE s.etablissement_id = $1 AND c.statut = 'ouverte' AND s.etat IN ('ouverte', 'prete')",
        )
        .bind(etab)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        for (sortie, jours) in campagnes {
            for (seuil, echeance) in SEUILS {
                if jours < 0 || echeance - jours <= TOLERANCE_JOURS {
                    continue;
                }
                sqlx::query(
                    "INSERT INTO ent_sortie_relance (id, etablissement_id, sortie_id, seuil, omise, destinataires_comptes, destinataires_sans_compte)
                     SELECT $1, $2, $3, $4, true, 0, 0
                      WHERE NOT EXISTS (SELECT 1 FROM ent_sortie_relance WHERE etablissement_id = $2 AND sortie_id = $3 AND seuil = $4)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(sortie)
                .bind(seuil)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            }
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }
}
