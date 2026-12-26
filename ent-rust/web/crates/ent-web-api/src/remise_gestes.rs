//! Socle 4, lot A5 : procuration temporaire, carte de retrait, fiche de secours. Le serveur décide de tout.

use ent_types::remise_gestes::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn mes_procurations(&self) -> Result<Vec<ProcurationDto>, ApiError> {
        self.appel(Methode::Get, "/famille/procurations", None)
            .await
    }

    pub async fn demander_procuration(&self, b: &ProcurationDemandeDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/famille/procurations", Some(corps(b)?))
            .await
    }

    pub async fn retirer_procuration(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/famille/procurations/{id}/revoquer"),
            None,
        )
        .await
    }

    pub async fn file_procurations(&self) -> Result<Vec<ProcurationDto>, ApiError> {
        self.appel(Methode::Get, "/remise/procurations", None).await
    }

    pub async fn decider_procuration(
        &self,
        id: Uuid,
        b: &ProcurationDecisionDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/remise/procurations/{id}/decision"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn revoquer_procuration(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/remise/procurations/{id}/revoquer"),
            None,
        )
        .await
    }

    pub async fn cartes_retrait(&self, eleve: Uuid) -> Result<CartesEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/remise/eleves/{eleve}/cartes"),
            None,
        )
        .await
    }

    pub async fn emettre_carte_retrait(
        &self,
        eleve: Uuid,
        b: &CarteEmissionDto,
    ) -> Result<CarteEmiseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/remise/eleves/{eleve}/cartes"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn revoquer_carte_retrait(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/remise/cartes/{id}/revoquer"),
            None,
        )
        .await
    }

    pub async fn verifier_carte_retrait(&self, code: String) -> Result<CarteVerifieeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/accueil/cartes-retrait/verifier",
            Some(corps(&CarteVerificationDto { code })?),
        )
        .await
    }

    /// `GET /accueil/fiche-secours` : le PDF du jour (la génération est journalisée par le serveur).
    pub async fn fiche_secours(&self) -> Result<Vec<u8>, ApiError> {
        self.absp_csv("/accueil/fiche-secours").await
    }
}
