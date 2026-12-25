//! Attestations (socle 25, lot P10) : routes `/paiements/attestations*` et `/paiements/mes-attestations` d'`ent-api`. Le serveur
//! décide (un payeur ne délivre que pour ses comptes, une somme due interdit le quitus) ; ce client transporte.

use ent_types::paiements_attestation::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `POST /paiements/attestations`.
    pub async fn attestation_delivrer(
        &self,
        d: &AttestationDemande,
    ) -> Result<AttestationDto, ApiError> {
        let corps = serde_json::to_value(d).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/paiements/attestations", Some(corps))
            .await
    }

    /// `GET /paiements/attestations?foyer_id=` (guichet).
    pub async fn attestations_foyer(&self, foyer: Uuid) -> Result<Vec<AttestationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/attestations?foyer_id={foyer}"),
            None,
        )
        .await
    }

    /// `GET /paiements/mes-attestations` (famille).
    pub async fn mes_attestations(&self) -> Result<Vec<AttestationDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/mes-attestations", None)
            .await
    }
}
