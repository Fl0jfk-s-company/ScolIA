//! Invitations à un événement de l'agenda : routes `/invitations/…` et `/evenements/{id}/invitation…`.

use ent_types::evenements_invitations::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

pub fn adresse_export_invites(id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/evenements/{id}/invitation/export.csv")
}

impl ApiClient {
    pub async fn mes_invitations_evenements(&self) -> Result<Vec<MonInvitationDto>, ApiError> {
        self.appel(Methode::Get, "/invitations/miennes", None).await
    }

    pub async fn repondre_invitation_evenement(
        &self,
        id: Uuid,
        b: &ReponseInvitationBody,
    ) -> Result<MonInvitationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/invitations/{id}/reponse"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn evenements_invitables(&self) -> Result<Vec<EvenementInvitableDto>, ApiError> {
        self.appel(Methode::Get, "/evenements-invitations", None)
            .await
    }

    pub async fn tableau_invitation(&self, id: Uuid) -> Result<TableauInvitationDto, ApiError> {
        self.appel(Methode::Get, &format!("/evenements/{id}/invitation"), None)
            .await
    }

    pub async fn regler_invitation(
        &self,
        id: Uuid,
        b: &ReglageInvitationBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/evenements/{id}/invitation"),
            Some(corps(b)?),
        )
        .await
    }

    /// `geste` : `ouvrir`, `clore` ou `relancer`.
    pub async fn geste_invitation(
        &self,
        id: Uuid,
        geste: &str,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evenements/{id}/invitation/{geste}"),
            Some(json!({})),
        )
        .await
    }

    pub async fn importer_invites_evenement(
        &self,
        id: Uuid,
        texte: String,
    ) -> Result<ImportInvitesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evenements/{id}/invites/import"),
            Some(corps(&ImportInvitesBody { texte })?),
        )
        .await
    }

    pub async fn saisir_invite_evenement(
        &self,
        id: Uuid,
        invite: Uuid,
        b: &ReponseInvitationBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/evenements/{id}/invites/{invite}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn pointer_invite_evenement(
        &self,
        id: Uuid,
        invite: Uuid,
        presents: Option<i16>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evenements/{id}/invites/{invite}/presence"),
            Some(corps(&PresenceInviteBody { presents })?),
        )
        .await
    }
}
