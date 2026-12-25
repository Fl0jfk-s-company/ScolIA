//! **Implémentation réelle des ports de sortie d'élève** (socle 27, palier G11 ; RGP-171 à RGP-174).
//!
//! * Compte (socle 2) : le lien `ent_eleve_compte` est **mis de côté** dans `eleve_compte_suspendu`, pas détruit ;
//!   la réintégration le rétablit. Les deux sens sont idempotents.
//! * Diffusions (socles 8, 16, 17) : un drapeau daté `eleve_diffusion_coupee` que les producteurs de diffusion
//!   consultent via [`diffusions_coupees`] ; rien n'est supprimé, la réintégration retire le drapeau.
//! * Famille (socle 8) : aucune API de prévenance n'existe encore ; le port renvoie une erreur explicite, l'étape
//!   reste donc à refaire à la passe suivante (jamais marquée faite à tort).

use crate::conservation_sortie::{PortFuture, PortsSortie};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PortsSortieEnt {
    pool: PgPool,
}

impl PortsSortieEnt {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Joue les requêtes dans une seule transaction d'établissement.
    async fn executer(&self, etab: Uuid, requetes: &[&str], eleve: Uuid) -> Result<(), String> {
        let mut tx = TenantTx::begin(&self.pool, etab)
            .await
            .map_err(|_| "ouverture".to_string())?;
        for q in requetes {
            sqlx::query(q)
                .bind(etab)
                .bind(eleve)
                .execute(&mut *tx)
                .await
                .map_err(|_| "requete".to_string())?;
        }
        tx.commit().await.map_err(|_| "validation".to_string())
    }
}

/// Vrai si les diffusions futures vers cet élève sont coupées (à consulter avant toute notification, message
/// ou annonce nominative).
pub async fn diffusions_coupees(
    pool: &PgPool,
    etab: Uuid,
    eleve: Uuid,
) -> Result<bool, sqlx::Error> {
    let mut tx = TenantTx::begin(pool, etab).await?;
    let r: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM eleve_diffusion_coupee WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(r.is_some())
}

impl PortsSortie for PortsSortieEnt {
    fn prevenir_famille(
        &self,
        _etab: Uuid,
        _eleve: Uuid,
        _acces_ferme_le: NaiveDate,
    ) -> PortFuture<'_> {
        Box::pin(async { Err("socle 8 : prévenance de la famille non branchée".to_string()) })
    }

    fn couper_diffusions(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_> {
        Box::pin(async move {
            self.executer(
                etab,
                &["INSERT INTO eleve_diffusion_coupee (etablissement_id, eleve_id) VALUES ($1, $2)
                   ON CONFLICT DO NOTHING"],
                eleve,
            )
            .await
        })
    }

    fn desactiver_compte(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_> {
        Box::pin(async move {
            self.executer(
                etab,
                &[
                    "INSERT INTO eleve_compte_suspendu (etablissement_id, eleve_id, user_id)
                     SELECT etablissement_id, eleve_id, user_id FROM ent_eleve_compte
                      WHERE etablissement_id = $1 AND eleve_id = $2
                     ON CONFLICT DO NOTHING",
                    "DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2",
                ],
                eleve,
            )
            .await
        })
    }

    fn reactiver_compte(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_> {
        Box::pin(async move {
            self.executer(
                etab,
                &[
                    "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id)
                     SELECT etablissement_id, eleve_id, user_id FROM eleve_compte_suspendu
                      WHERE etablissement_id = $1 AND eleve_id = $2
                     ON CONFLICT DO NOTHING",
                    "DELETE FROM eleve_compte_suspendu WHERE etablissement_id = $1 AND eleve_id = $2",
                    "DELETE FROM eleve_diffusion_coupee WHERE etablissement_id = $1 AND eleve_id = $2",
                ],
                eleve,
            )
            .await
        })
    }
}
