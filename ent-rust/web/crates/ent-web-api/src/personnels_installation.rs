//! Arrivée enrichie (socle 6, lot P16) : prise de fonctions, procès-verbal, dossier d'arrivée. Routes `/personnels/…` d'`ent-api`.

use ent_types::personnels_installation::*;
use ent_types::personnels_prevision::{DefiEtatServiceDto, SignerEtatServiceBody};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::communication::base64_encoder;
use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn dossier_arrivee(&self, agent: Uuid) -> Result<DossierArriveeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/agents/{agent}/dossier-arrivee"),
            None,
        )
        .await
    }

    pub async fn mon_dossier_arrivee(&self) -> Result<DossierArriveeDto, ApiError> {
        self.appel(Methode::Get, "/personnels/moi/dossier-arrivee", None)
            .await
    }

    pub async fn installer_agent(
        &self,
        engagement: Uuid,
        b: &InstallerBody,
    ) -> Result<DossierArriveeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/engagements/{engagement}/installation"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn dossier_arrivee_demander(
        &self,
        agent: Uuid,
        b: &DemanderPiecesBody,
    ) -> Result<DossierArriveeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/agents/{agent}/dossier-arrivee/demandes"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn dossier_arrivee_annuler(&self, demande: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/dossier-arrivee/demandes/{demande}/annulation"),
            None,
        )
        .await
    }

    /// Un PDF, ou les photos des pages dans l'ordre.
    pub async fn dossier_arrivee_deposer(
        &self,
        demande: Uuid,
        pages: &[Vec<u8>],
    ) -> Result<(), ApiError> {
        let b = DeposerPieceArriveeBody {
            fichiers_base64: pages.iter().map(|p| base64_encoder(p)).collect(),
        };
        self.appel(
            Methode::Post,
            &format!("/personnels/moi/dossier-arrivee/demandes/{demande}/depot"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn dossier_arrivee_controler(
        &self,
        piece: Uuid,
        b: &ControlerPieceArriveeBody,
    ) -> Result<DossierArriveeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/dossier-arrivee/pieces/{piece}/controle"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn installation_defi(&self, id: Uuid) -> Result<DefiEtatServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/moi/installations/{id}/signature/defi"),
            None,
        )
        .await
    }

    pub async fn installation_signer(
        &self,
        id: Uuid,
        defi_id: Uuid,
        credential: Value,
    ) -> Result<(), ApiError> {
        let b = SignerEtatServiceBody {
            defi_id,
            credential,
        };
        self.appel(
            Methode::Post,
            &format!("/personnels/moi/installations/{id}/signature"),
            Some(json!(b)),
        )
        .await
    }
}
