//! Socle 18, lot FO8 « traductions » (`docs/socles/18_FORMULAIRES.md`, `ent_acc_traduction`, migration 7209).
//!
//! La traduction est **saisie par l'établissement** (`autorisations.parametrer`) pour la version publiée en cours. Aucun
//! service externe ne traduit quoi que ce soit. Le texte français fait foi et reste toujours servi à la famille.

use crate::accords::TraductionVue;
use crate::accords_service::introuvable;
use crate::accords_verifier::{objet_par_code, version_en_cours};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

pub const LONGUEUR_MAX_TRADUCTION: usize = 20_000;

/// Ce que l'établissement voit pour traduire : le français de la version en cours et les traductions saisies.
#[derive(Debug, Clone, Serialize)]
pub struct TraductionsObjet {
    pub version: i32,
    pub texte_francais: String,
    pub traductions: Vec<TraductionVue>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TraductionSaisie {
    /// Version affichée à l'écran : un texte publié entre-temps fait refuser la saisie.
    pub version_vue: i32,
    pub texte: String,
}

/// Code de langue (`en`, `ar`, `por`…), jamais le français qui est le texte de référence.
pub fn langue_admise(l: &str) -> bool {
    (2..=3).contains(&l.len())
        && l.chars().all(|c| c.is_ascii_lowercase())
        && l != "fr"
        && l != "fra"
        && l != "fre"
}

pub(crate) async fn traductions_de(
    conn: &mut PgConnection,
    etab: Uuid,
    version_id: Uuid,
) -> Result<Vec<TraductionVue>, EntDbError> {
    let l: Vec<(String, String)> = sqlx::query_as(
        "SELECT langue, texte FROM ent_acc_traduction WHERE etablissement_id = $1 AND version_id = $2 ORDER BY langue",
    )
    .bind(etab)
    .bind(version_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(langue, texte)| TraductionVue { langue, texte })
        .collect())
}

impl PgEnt {
    pub async fn accords_traductions(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
    ) -> Result<TraductionsObjet, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let o = objet_par_code(&mut tx, etab, code)
            .await?
            .ok_or_else(introuvable)?;
        let (version_id, numero, texte, ..) =
            version_en_cours(&mut tx, etab, o.id)
                .await?
                .ok_or(EntDbError::ConflitDossier(
                    "aucune version publiée à traduire",
                ))?;
        let traductions = traductions_de(&mut tx, etab, version_id).await?;
        Ok(TraductionsObjet {
            version: numero,
            texte_francais: texte,
            traductions,
        })
    }

    /// Saisit, remplace ou (texte vide) retire la traduction d'une langue pour la version en cours.
    pub async fn accords_traduire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        langue: &str,
        saisie: TraductionSaisie,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsParametrer)
            .await?;
        if !langue_admise(langue) {
            return Err(EntDbError::SaisieInvalide(
                "langue invalide (le français est le texte de référence)",
            ));
        }
        let texte = saisie.texte.trim();
        if texte.chars().count() > LONGUEUR_MAX_TRADUCTION {
            return Err(EntDbError::SaisieInvalide(
                "traduction trop longue (20 000 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let o = objet_par_code(&mut tx, etab, code)
            .await?
            .ok_or_else(introuvable)?;
        let (version_id, numero, ..) =
            version_en_cours(&mut tx, etab, o.id)
                .await?
                .ok_or(EntDbError::ConflitDossier(
                    "aucune version publiée à traduire",
                ))?;
        if numero != saisie.version_vue {
            return Err(EntDbError::ConflitDossier(
                "le texte français a changé : rechargez avant de traduire",
            ));
        }
        if texte.is_empty() {
            sqlx::query("DELETE FROM ent_acc_traduction WHERE etablissement_id = $1 AND version_id = $2 AND langue = $3")
                .bind(etab)
                .bind(version_id)
                .bind(langue)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query(
                "INSERT INTO ent_acc_traduction (id, etablissement_id, version_id, langue, texte, redige_par_user_id)
                 VALUES ($1,$2,$3,$4,$5,$6)
                 ON CONFLICT (etablissement_id, version_id, langue)
                 DO UPDATE SET texte = EXCLUDED.texte, redige_par_user_id = EXCLUDED.redige_par_user_id, modifie_le = now()",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(version_id)
            .bind(langue)
            .bind(texte)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_francais_n_est_jamais_une_traduction() {
        for l in ["en", "ar", "por"] {
            assert!(langue_admise(l), "{l}");
        }
        for l in ["fr", "fra", "FR", "e", "english", "en-GB", ""] {
            assert!(!langue_admise(l), "{l}");
        }
    }
}
