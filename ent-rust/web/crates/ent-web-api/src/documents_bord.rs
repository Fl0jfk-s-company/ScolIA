//! Tableau de bord des documents (socle 7, DCT-126).

use ent_types::documents_bord::LigneBordDocumentsDto;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn documents_bord(&self) -> Result<Vec<LigneBordDocumentsDto>, ApiError> {
        self.appel(Methode::Get, "/documents/bord", None).await
    }
}
