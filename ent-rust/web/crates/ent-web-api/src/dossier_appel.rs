//! Socle 4 : « qui recevra » et « appeler la famille » (A11), import d'identifiants (A10).
//! Le serveur décide de tout (droits, cloisonnement, règles) ; ce client transporte.

use ent_types::dossier_destinataires::{
    ApercuDestinatairesDto, ApercuImportIdentifiantsDto, ImportIdentifiantsBody, JoignablesDto,
    ResultatImportIdentifiantsDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `nature` : `information`, `bulletin` ou `vie_scolaire`.
    pub async fn apercu_destinataires(
        &self,
        eleve: Uuid,
        nature: &str,
    ) -> Result<ApercuDestinatairesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve}/destinataires?nature={nature}"),
            None,
        )
        .await
    }

    /// `motif` : `urgence` ou `absence`.
    pub async fn joignables(&self, eleve: Uuid, motif: &str) -> Result<JoignablesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve}/joignables?motif={motif}"),
            None,
        )
        .await
    }

    pub async fn apercu_import_identifiants(
        &self,
        b: &ImportIdentifiantsBody,
    ) -> Result<ApercuImportIdentifiantsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/dossier/identifiants/import/apercu",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn appliquer_import_identifiants(
        &self,
        b: &ImportIdentifiantsBody,
    ) -> Result<ResultatImportIdentifiantsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/dossier/identifiants/import",
            Some(corps(b)?),
        )
        .await
    }
}
