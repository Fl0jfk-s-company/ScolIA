//! Pertes, dégradations et barèmes (socle 44, lot RM6) : routes `/materiel/pertes*` d'`ent-api`.

use ent_types::materiel_pertes::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn pertes_tableau(&self) -> Result<PertesTableauDto, ApiError> {
        self.appel(Methode::Get, "/materiel/pertes", None).await
    }

    pub async fn pertes_declarer(&self, s: &DeclarationPerteDto) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/materiel/pertes", Some(corps(s)?))
            .await
    }

    pub async fn pertes_reglage(&self, s: &ReglagePertesDto) -> Result<ReglagePertesDto, ApiError> {
        self.appel(Methode::Post, "/materiel/pertes/reglage", Some(corps(s)?))
            .await
    }

    pub async fn pertes_bareme(&self, s: &BaremeSaisieDto) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/materiel/pertes/baremes", Some(corps(s)?))
            .await
    }

    pub async fn pertes_transmettre(
        &self,
        s: &TransmissionPerteDto,
    ) -> Result<ExportPertesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/pertes/transmission",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn pertes_calculer(
        &self,
        id: Uuid,
        s: &CalculPerteDto,
    ) -> Result<PropositionPerteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/pertes/{id}/calcul"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn pertes_decider(&self, id: Uuid, s: &DecisionPerteDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/pertes/{id}/decision"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn pertes_contester(
        &self,
        id: Uuid,
        s: &ContestationPerteDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/pertes/{id}/contestation"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn pertes_revoir(&self, id: Uuid, s: &RevuePerteDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/pertes/{id}/revue"),
            Some(corps(s)?),
        )
        .await
    }
}
