//! Pouvoirs de signature, délégations par objet et intérim de direction (socle 6, lot P6) : routes
//! `/personnels/delegations*`, `/personnels/signature/*` et `/personnels/moi/signature` d'`ent-api`, inchangées.
//! Les droits (`delegations.gerer`, `signature.habiliter`, fonction de chef d'établissement) et l'anti-escalade sont
//! décidés par le serveur ; les types sont ceux d'`ent-types::personnels_delegations`.

use ent_types::personnels_delegations::{
    DelegationObjetDto, DeleguerSignatureBody, HabilitationDto, HabiliterBody, OrganiserInterimBody,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /personnels/moi/signature` : mes pouvoirs de signature (habilitations, délégations reçues, intérim).
    pub async fn mes_pouvoirs_signature(&self) -> Result<Vec<HabilitationDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/moi/signature", None)
            .await
    }

    /// `GET /personnels/delegations` : délégations par objet (mission, signature, intérim) de l'établissement.
    pub async fn delegations_par_objet(&self) -> Result<Vec<DelegationObjetDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/delegations", None)
            .await
    }

    /// `POST /personnels/delegations/signature` (201) : délègue SA signature jusqu'à une date.
    pub async fn deleguer_signature(
        &self,
        corps_demande: &DeleguerSignatureBody,
    ) -> Result<DelegationObjetDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/delegations/signature",
            Some(corps(corps_demande)?),
        )
        .await
    }

    /// `POST /personnels/delegations/interim` (201) : organise l'intérim de direction.
    pub async fn organiser_interim(
        &self,
        corps_demande: &OrganiserInterimBody,
    ) -> Result<DelegationObjetDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/delegations/interim",
            Some(corps(corps_demande)?),
        )
        .await
    }

    /// `GET /personnels/signature/habilitations`.
    pub async fn habilitations_signature(&self) -> Result<Vec<HabilitationDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/signature/habilitations", None)
            .await
    }

    /// `POST /personnels/signature/habilitations` (201) : seul le chef d'établissement habilite.
    pub async fn habiliter_signature(
        &self,
        corps_demande: &HabiliterBody,
    ) -> Result<HabilitationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/signature/habilitations",
            Some(corps(corps_demande)?),
        )
        .await
    }

    /// `POST /personnels/signature/habilitations/{id}/retirer`.
    pub async fn retirer_habilitation(&self, id: Uuid) -> Result<HabilitationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/signature/habilitations/{id}/retirer"),
            None,
        )
        .await
    }
}
