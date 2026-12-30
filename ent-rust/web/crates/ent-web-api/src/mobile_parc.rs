//! Socle 11, lot MB7 : mes téléphones (déclarer une perte) et parc de l'établissement (routes `/mobile/*` d'`ent-api`).

pub use ent_types::mobile_baux::{
    AppareilParcDto, InventairePerteDto, ProfilHorsLigneDto, ProfilReglageSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Un de mes téléphones (`GET /mobile/appareils`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct MonTelephone {
    pub id: Uuid,
    pub nom: String,
    pub plateforme: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub derniere_vue_le: chrono::DateTime<chrono::Utc>,
    pub revoque_le: Option<chrono::DateTime<chrono::Utc>>,
}

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn mes_telephones(&self) -> Result<Vec<MonTelephone>, ApiError> {
        self.appel(Methode::Get, "/mobile/appareils", None).await
    }

    pub async fn telephone_perdu(&self, id: Uuid) -> Result<InventairePerteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/mobile/appareils/{id}/perdu"),
            None,
        )
        .await
    }

    pub async fn parc_telephones(&self) -> Result<Vec<AppareilParcDto>, ApiError> {
        self.appel(Methode::Get, "/mobile/parc", None).await
    }

    pub async fn parc_telephone_perdu(&self, id: Uuid) -> Result<InventairePerteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/mobile/parc/appareils/{id}/perdu"),
            None,
        )
        .await
    }

    pub async fn parc_effacer_personne(&self, id: Uuid) -> Result<u64, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/mobile/parc/personnes/{id}/purge"),
            None,
        )
        .await
    }

    pub async fn profils_hors_ligne(&self) -> Result<Vec<ProfilHorsLigneDto>, ApiError> {
        self.appel(Methode::Get, "/mobile/parc/profils", None).await
    }

    pub async fn regler_profil_hors_ligne(
        &self,
        b: &ProfilReglageSaisieDto,
    ) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/mobile/parc/profils", corps(b)?)
            .await
    }
}
