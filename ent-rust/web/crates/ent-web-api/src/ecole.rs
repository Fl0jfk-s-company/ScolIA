//! Service du premier degré (socle 50) : routes `/ecoles/*` d'`ent-api`.

use crate::{ApiClient, ApiError, EcoleProfilApi, Methode};

impl ApiClient {
    /// `GET /ecoles` : profils des écoles de l'établissement.
    pub async fn ecoles(&self) -> Result<Vec<EcoleProfilApi>, ApiError> {
        self.appel(Methode::Get, "/ecoles", None).await
    }
}
