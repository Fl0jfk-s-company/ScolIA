//! Invitation en une fois des comptes en attente (`/comptes/invitations/…`) et lot des agents
//! (`POST /personnels/invitations/lot`).

use ent_types::comptes_invitations::{
    ApercuInvitationsDto, EnvoiInvitationsDto, ResultatInvitationDto,
};
use ent_types::personnels::{InvitationLotLigneDto, InvitationsLotBody};

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn invitations_en_attente(&self) -> Result<ApercuInvitationsDto, ApiError> {
        self.appel(Methode::Get, "/comptes/invitations/attente", None)
            .await
    }

    pub async fn envoyer_invitations(
        &self,
        demande: &EnvoiInvitationsDto,
    ) -> Result<Vec<ResultatInvitationDto>, ApiError> {
        let corps = serde_json::to_value(demande).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/comptes/invitations/envoyer", Some(corps))
            .await
    }

    /// `apercu = true` : aucun envoi ni écriture.
    pub async fn inviter_agents_en_lot(
        &self,
        demande: &InvitationsLotBody,
    ) -> Result<Vec<InvitationLotLigneDto>, ApiError> {
        let corps = serde_json::to_value(demande).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/personnels/invitations/lot", Some(corps))
            .await
    }
}
