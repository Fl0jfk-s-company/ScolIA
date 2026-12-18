//! Socle 30 (assistant IA), lot CH7b : routes `/ia/documents*` d'`ent-api` (types d'`ent-types::ia_documents`).

use ent_types::ia_documents::{
    CreerDocumentIaBody, DocumentGereIa, QuestionDocumentIaBody, ReponseDocumentIa,
};

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST /ia/documents/rechercher` : recherche seule (sans modèle) dans les documents publiés pour la personne.
    pub async fn ia_documents_rechercher(
        &self,
        b: &QuestionDocumentIaBody,
    ) -> Result<ReponseDocumentIa, ApiError> {
        self.appel(Methode::Post, "/ia/documents/rechercher", corps(b)?)
            .await
    }

    /// `POST /ia/documents/question` : question ; sources toujours rendues, réponse produite seulement si le modèle a répondu.
    pub async fn ia_documents_question(
        &self,
        b: &QuestionDocumentIaBody,
    ) -> Result<ReponseDocumentIa, ApiError> {
        self.appel(Methode::Post, "/ia/documents/question", corps(b)?)
            .await
    }

    /// `GET /ia/documents` : les entrées de l'établissement (gestion, `ia.parametrer`).
    pub async fn ia_documents(&self) -> Result<Vec<DocumentGereIa>, ApiError> {
        self.appel(Methode::Get, "/ia/documents", None).await
    }

    /// `POST /ia/documents` : crée une entrée, à valider par une autre personne.
    pub async fn ia_document_creer(&self, b: &CreerDocumentIaBody) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/ia/documents", corps(b)?)
            .await
            .map(|_| ())
    }

    /// `GET /ia/documents/{id}/texte` : le texte d'une entrée, à lire avant de la valider (`ia.parametrer`).
    pub async fn ia_document_texte(&self, id: uuid::Uuid) -> Result<serde_json::Value, ApiError> {
        self.appel(Methode::Get, &format!("/ia/documents/{id}/texte"), None)
            .await
    }

    /// `POST /ia/documents/{id}/valider` ou `/retirer`.
    pub async fn ia_document_decider(&self, id: uuid::Uuid, action: &str) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/ia/documents/{id}/{action}"), None)
            .await
    }
}
