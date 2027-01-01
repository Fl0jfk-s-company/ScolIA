//! Socle 17, lots AN8 et AN12 : représentants, partenaires, pastorale, écran du hall.

use ent_types::publications::{ConfirmationPublicationBody, PublicationDto};
use ent_types::publications_an8::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn mes_mandats_representant(&self) -> Result<Vec<MandatDto>, ApiError> {
        self.appel(Methode::Get, "/publications/mandats/miens", None)
            .await
    }

    pub async fn mandats_representants(&self) -> Result<Vec<MandatDto>, ApiError> {
        self.appel(Methode::Get, "/publications/mandats", None)
            .await
    }

    pub async fn creer_mandat_representant(&self, b: &MandatBody) -> Result<Value, ApiError> {
        self.appel(Methode::Post, "/publications/mandats", Some(corps(b)?))
            .await
    }

    pub async fn retirer_mandat_representant(&self, id: Uuid) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/mandats/{id}/retirer"),
            Some(json!({})),
        )
        .await
    }

    pub async fn publications_representants(
        &self,
        toutes: bool,
    ) -> Result<Vec<PublicationRepresentantDto>, ApiError> {
        let chemin = if toutes {
            "/publications/representants/toutes"
        } else {
            "/publications/representants"
        };
        self.appel(Methode::Get, chemin, None).await
    }

    pub async fn creer_publication_representant(
        &self,
        b: &RedactionRepresentantBody,
    ) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            "/publications/representants",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn apercu_representant(&self, id: Uuid) -> Result<ApercuRepresentantDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/representants/{id}/apercu"),
            Some(json!({})),
        )
        .await
    }

    pub async fn publier_representant(
        &self,
        id: Uuid,
        b: &ConfirmationPublicationBody,
    ) -> Result<ApercuRepresentantDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/representants/{id}/publier"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn retirer_representant(&self, id: Uuid, motif: &str) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/representants/{id}/retirer"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn suspendre_representant(
        &self,
        id: Uuid,
        b: &SuspensionBody,
    ) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/representants/{id}/suspendre"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn suite_suspension(&self, id: Uuid, suite: &str) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/representants/{id}/suite"),
            Some(json!({ "suite": suite })),
        )
        .await
    }

    pub async fn creer_information_partenaire(
        &self,
        b: &PartenaireBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(Methode::Post, "/publications/partenaires", Some(corps(b)?))
            .await
    }

    pub async fn activer_pastorale(&self) -> Result<Value, ApiError> {
        self.appel(Methode::Post, "/publications/pastorale", Some(json!({})))
            .await
    }

    pub async fn ecrans_hall(&self) -> Result<Vec<EcranDto>, ApiError> {
        self.appel(Methode::Get, "/publications/ecrans", None).await
    }

    pub async fn declarer_ecran(&self, b: &EcranBody) -> Result<EcranCreeDto, ApiError> {
        self.appel(Methode::Post, "/publications/ecrans", Some(corps(b)?))
            .await
    }

    pub async fn horaires_ecran(&self, id: Uuid, horaires: &str) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/ecrans/{id}/horaires"),
            Some(json!({ "horaires": horaires })),
        )
        .await
    }

    pub async fn revoquer_ecran(&self, id: Uuid) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/ecrans/{id}/revoquer"),
            Some(json!({})),
        )
        .await
    }

    pub async fn candidates_ecran(&self) -> Result<Vec<CandidateEcranDto>, ApiError> {
        self.appel(Methode::Get, "/publications/ecrans/candidates", None)
            .await
    }

    pub async fn marquer_ecran(&self, id: Uuid, b: &MarqueEcranBody) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/ecran"),
            Some(corps(b)?),
        )
        .await
    }

    /// Public : le jeton voyage dans le corps.
    pub async fn flux_ecran(&self, jeton: String) -> Result<FluxEcranDto, ApiError> {
        self.appel(
            Methode::Post,
            "/affichage/flux",
            Some(json!({ "jeton": jeton })),
        )
        .await
    }
}
