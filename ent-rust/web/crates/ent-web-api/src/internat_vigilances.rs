//! Internat (socle 41, lot I4) : vigilances codées sur un interne (suivi rapproché, premier
//! mois, accompagnement du coucher) et ouverture du circuit « préoccupation » du socle 36, sans
//! aucun contenu. Routes d'`ent-api/src/internat_vie.rs`.

use ent_types::internat_vie::{
    PreoccupationAccuseDto, PreoccupationDto, VigilanceDto, VigilanceSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/eleves/{id}/vigilances`.
    pub async fn vigilances_eleve_internat(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<VigilanceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/vigilances"),
            None,
        )
        .await
    }

    /// `POST /internat/vigilances`.
    pub async fn poser_vigilance_internat(
        &self,
        body: &VigilanceSaisieDto,
    ) -> Result<VigilanceDto, ApiError> {
        self.appel(Methode::Post, "/internat/vigilances", Some(corps(body)?))
            .await
    }

    /// `POST /internat/vigilances/{id}/revue` : revue hebdomadaire.
    pub async fn reviser_vigilance_internat(&self, id: Uuid) -> Result<VigilanceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/vigilances/{id}/revue"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /internat/vigilances/{id}/levee`.
    pub async fn lever_vigilance_internat(&self, id: Uuid) -> Result<VigilanceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/vigilances/{id}/levee"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /internat/preoccupations` : ouvre le circuit du socle 36 ; aucun contenu n'est écrit ici.
    pub async fn ouvrir_preoccupation_internat(
        &self,
        eleve: Uuid,
    ) -> Result<PreoccupationAccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/preoccupations",
            Some(corps(&PreoccupationDto { eleve_id: eleve })?),
        )
        .await
    }
}
