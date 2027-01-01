//! Pièces attendues et accords des responsables (socle 3, lots I3 et I4) : routes `/inscriptions/dossiers/{id}/…`
//! d'`ent-api/src/inscriptions_pieces.rs` ; types d'`ent-types::inscriptions_pieces`. Le contrôle d'une pièce, la
//! règle d'accord et les droits restent décidés par le serveur. Les fichiers se déposent en base64 ; la lecture d'un
//! fichier par le personnel est un lien direct vers `…/pieces/{code}/fichier` (pièce jointe, jamais dans la page).

use ent_types::inscriptions_pieces::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, ClientPreinscription, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /inscriptions/famille/reinscriptions/{id}/pieces` (responsable connecté).
    pub async fn pieces_reinscription(
        &self,
        dossier: Uuid,
    ) -> Result<Vec<PieceAttendueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/famille/reinscriptions/{dossier}/pieces"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/famille/reinscriptions/{id}/pieces/{code}/fichiers`.
    pub async fn deposer_reinscription(
        &self,
        dossier: Uuid,
        code: &str,
        b: &DepotFichiersBody,
    ) -> Result<DepotPieceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/famille/reinscriptions/{dossier}/pieces/{code}/fichiers"),
            corps(b)?,
        )
        .await
    }

    /// `GET /inscriptions/campagnes/{id}/pieces-regles`.
    pub async fn inscription_regles_pieces(
        &self,
        campagne: Uuid,
    ) -> Result<Vec<ReglePieceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/campagnes/{campagne}/pieces-regles"),
            None,
        )
        .await
    }

    /// `PUT /inscriptions/campagnes/{id}/pieces-regles`.
    pub async fn inscription_definir_regles_pieces(
        &self,
        campagne: Uuid,
        b: &ReglesPiecesBody,
    ) -> Result<Vec<ReglePieceDto>, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/inscriptions/campagnes/{campagne}/pieces-regles"),
            corps(b)?,
        )
        .await
    }

    /// `GET /inscriptions/dossiers/{id}/pieces-attendues`.
    pub async fn inscription_pieces_attendues(
        &self,
        dossier: Uuid,
    ) -> Result<Vec<PieceAttendueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{dossier}/pieces-attendues"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/pieces/{code}/fichiers` : dépôt au guichet (scan ou photos reçus au secrétariat).
    pub async fn inscription_deposer_guichet(
        &self,
        dossier: Uuid,
        code: &str,
        b: &DepotFichiersBody,
    ) -> Result<DepotPieceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/pieces/{code}/fichiers"),
            corps(b)?,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/pieces/{code}/controle` : accepter, refuser ou dispenser une pièce.
    pub async fn inscription_controler_piece(
        &self,
        dossier: Uuid,
        code: &str,
        b: &ControlePieceBody,
    ) -> Result<Vec<PieceAttendueDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/pieces/{code}/controle"),
            corps(b)?,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/pieces/{code}/reutiliser` : reprendre la pièce d'un autre dossier de la famille.
    pub async fn inscription_reutiliser_piece(
        &self,
        dossier: Uuid,
        code: &str,
        source: Uuid,
    ) -> Result<Vec<PieceAttendueDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/pieces/{code}/reutiliser"),
            Some(json!({ "source_dossier_id": source })),
        )
        .await
    }

    /// `GET /inscriptions/dossiers/{id}/accords`.
    pub async fn inscription_accords(&self, dossier: Uuid) -> Result<AccordsDossierDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{dossier}/accords"),
            None,
        )
        .await
    }

    /// `POST …/accords/demander` : relancer l'accord des responsables (tous, ou les rangs donnés). Renvoie le nombre de demandes.
    pub async fn inscription_demander_accords(
        &self,
        dossier: Uuid,
        rangs: Vec<i16>,
    ) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/accords/demander"),
            corps(&DemanderAccordsBody { rangs })?,
        )
        .await
    }

    /// `POST …/accords/papier` : accord ou refus recueilli sur papier.
    pub async fn inscription_accord_papier(
        &self,
        dossier: Uuid,
        b: &AccordPapierBody,
    ) -> Result<AccordsDossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/accords/papier"),
            corps(b)?,
        )
        .await
    }

    /// `POST …/accords/desaccord` : consigner le désaccord d'un responsable.
    pub async fn inscription_desaccord(
        &self,
        dossier: Uuid,
        b: &DesaccordBody,
    ) -> Result<AccordsDossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/accords/desaccord"),
            corps(b)?,
        )
        .await
    }

    /// `POST …/accords/dispenser` : dispenser un responsable de l'accord (décision de la direction, motivée).
    pub async fn inscription_dispenser_accord(
        &self,
        dossier: Uuid,
        b: &DispenseAccordBody,
    ) -> Result<AccordsDossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/accords/dispenser"),
            corps(b)?,
        )
        .await
    }

    /// `POST …/accords/lever` : lever un désaccord (accord écrit ou décision de justice).
    pub async fn inscription_lever_desaccord(
        &self,
        dossier: Uuid,
        b: &LeverDesaccordBody,
    ) -> Result<AccordsDossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/accords/lever"),
            corps(b)?,
        )
        .await
    }
}

impl ClientPreinscription {
    /// `GET /preinscription/dossiers/{id}/pieces-attendues`.
    pub async fn pieces_attendues(&self, dossier: Uuid) -> Result<Vec<PieceAttendueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/preinscription/dossiers/{dossier}/pieces-attendues"),
            None,
        )
        .await
    }

    /// `POST /preinscription/dossiers/{id}/pieces/{code}/fichiers`.
    pub async fn deposer_fichiers(
        &self,
        dossier: Uuid,
        code: &str,
        b: &DepotFichiersBody,
    ) -> Result<DepotPieceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/preinscription/dossiers/{dossier}/pieces/{code}/fichiers"),
            corps(b)?,
        )
        .await
    }
}
