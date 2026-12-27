//! Échéances du bâtiment : routes `/batiment/*` d'`ent-api`.

use ent_types::batiment::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Fichier renvoyé en base64 (pièce ou registre).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FichierBatiment {
    pub nom: String,
    pub mime: String,
    pub contenu_base64: String,
}

fn corps<T: serde::Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn batiment_tableau(&self) -> Result<BatimentTableauDto, ApiError> {
        self.appel(Methode::Get, "/batiment/controles", None).await
    }

    pub async fn batiment_controle(&self, id: Uuid) -> Result<ControleDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/batiment/controles/{id}"), None)
            .await
    }

    pub async fn batiment_enregistrer(
        &self,
        id: Option<Uuid>,
        b: &ControleBody,
    ) -> Result<ControleDto, ApiError> {
        match id {
            Some(id) => {
                self.appel(
                    Methode::Put,
                    &format!("/batiment/controles/{id}"),
                    corps(b)?,
                )
                .await
            }
            None => {
                self.appel(Methode::Post, "/batiment/controles", corps(b)?)
                    .await
            }
        }
    }

    pub async fn batiment_modeles(&self) -> Result<Vec<ModeleControleDto>, ApiError> {
        self.appel(Methode::Get, "/batiment/modeles", None).await
    }

    pub async fn batiment_appliquer_modeles(
        &self,
        b: &AppliquerModelesControleBody,
    ) -> Result<Vec<ModeleControleDto>, ApiError> {
        self.appel(Methode::Post, "/batiment/modeles/appliquer", corps(b)?)
            .await
    }

    pub async fn batiment_passage(
        &self,
        id: Uuid,
        b: &PassageBody,
    ) -> Result<ControleDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/batiment/controles/{id}/passages"),
            corps(b)?,
        )
        .await
    }

    pub async fn batiment_lever(&self, reserve: Uuid) -> Result<ControleDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/batiment/reserves/{reserve}/lever"),
            None,
        )
        .await
    }

    pub async fn batiment_intervention(
        &self,
        reserve: Uuid,
    ) -> Result<ControleDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/batiment/reserves/{reserve}/intervention"),
            None,
        )
        .await
    }

    pub async fn batiment_piece_ajouter(
        &self,
        controle: Uuid,
        b: &PieceBody,
    ) -> Result<ControleDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/batiment/controles/{controle}/pieces"),
            corps(b)?,
        )
        .await
    }

    pub async fn batiment_piece_retirer(&self, piece: Uuid) -> Result<ControleDetailDto, ApiError> {
        self.appel(Methode::Delete, &format!("/batiment/pieces/{piece}"), None)
            .await
    }

    pub async fn batiment_piece(&self, piece: Uuid) -> Result<FichierBatiment, ApiError> {
        self.appel(Methode::Get, &format!("/batiment/pieces/{piece}"), None)
            .await
    }

    /// `du` et `au` au format « AAAA-MM-JJ ».
    pub async fn batiment_registre(&self, du: &str, au: &str) -> Result<FichierBatiment, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/batiment/registre.pdf?du={du}&au={au}"),
            None,
        )
        .await
    }
}
