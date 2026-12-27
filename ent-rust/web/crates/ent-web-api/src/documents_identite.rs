//! Identité des documents (socle 7) : routes `/documents/identite…` d'`ent-api`. Le droit
//! (`documents.modeles.parametrer`) est décidé par le serveur ; types d'`ent-types::documents_identite`.

use ent_types::documents_identite::{IdentiteDocumentsBody, IdentiteDocumentsDto};
use serde_json::json;

use crate::communication::{base64_encoder, encoder_requete};
use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /documents/identite`.
    pub async fn identite_documents(&self) -> Result<IdentiteDocumentsDto, ApiError> {
        self.appel(Methode::Get, "/documents/identite", None).await
    }

    /// `PUT /documents/identite`.
    pub async fn enregistrer_identite_documents(
        &self,
        b: &IdentiteDocumentsBody,
    ) -> Result<IdentiteDocumentsDto, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/documents/identite", Some(corps))
            .await
    }

    /// `GET /documents/elimination` : l'effacement en fin de conservation est-il allumé ?
    pub async fn elimination_documents(&self) -> Result<bool, ApiError> {
        let v: serde_json::Value = self
            .appel(Methode::Get, "/documents/elimination", None)
            .await?;
        Ok(v["actif"].as_bool().unwrap_or(false))
    }

    /// `PUT /documents/elimination`.
    pub async fn regler_elimination_documents(&self, actif: bool) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                "/documents/elimination",
                Some(json!({ "actif": actif })),
            )
            .await?;
        Ok(())
    }

    /// `PUT /documents/identite/logo`.
    pub async fn deposer_logo_documents(
        &self,
        octets: &[u8],
    ) -> Result<IdentiteDocumentsDto, ApiError> {
        let corps = json!({ "contenu_base64": base64_encoder(octets) });
        self.appel(Methode::Put, "/documents/identite/logo", Some(corps))
            .await
    }

    /// `DELETE /documents/identite/logo`.
    pub async fn retirer_logo_documents(&self) -> Result<IdentiteDocumentsDto, ApiError> {
        self.appel(Methode::Delete, "/documents/identite/logo", None)
            .await
    }

    /// `GET /documents/identite/apercu` : un certificat d'exemple dans le style demandé.
    pub async fn apercu_identite_documents(
        &self,
        style: &str,
        couleur: &str,
    ) -> Result<Vec<u8>, ApiError> {
        let chemin = format!(
            "/documents/identite/apercu?style={}&couleur={}",
            encoder_requete(style),
            encoder_requete(couleur)
        );
        let (statut, octets) =
            crate::transport::envoyer_octets(&self.url(&chemin), self.auth()).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }
}
