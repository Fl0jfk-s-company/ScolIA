//! Mobilité internationale des stages (socle 39, lot ST9) : appels de `/stages/dossiers/{id}/mobilite` et de
//! l'organisme étranger.

use ent_types::stages_mobilite::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    async fn mobilite_envoyer<T: serde::Serialize>(
        &self,
        methode: Methode,
        chemin: &str,
        b: &T,
    ) -> Result<(), ApiError> {
        let b = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self.appel(methode, chemin, Some(b)).await?;
        Ok(())
    }

    pub async fn stages_mobilite(&self, id: Uuid) -> Result<MobiliteDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/dossiers/{id}/mobilite"),
            None,
        )
        .await
    }

    pub async fn stages_declarer_mobilite(
        &self,
        id: Uuid,
        b: &DeclarerMobiliteBody,
    ) -> Result<(), ApiError> {
        self.mobilite_envoyer(Methode::Put, &format!("/stages/dossiers/{id}/mobilite"), b)
            .await
    }

    pub async fn stages_retirer_mobilite(
        &self,
        id: Uuid,
        b: &RetirerMobiliteBody,
    ) -> Result<(), ApiError> {
        self.mobilite_envoyer(
            Methode::Post,
            &format!("/stages/dossiers/{id}/mobilite/retrait"),
            b,
        )
        .await
    }

    pub async fn stages_piece_mobilite(
        &self,
        id: Uuid,
        code: &str,
        b: &PieceMobiliteBody,
    ) -> Result<(), ApiError> {
        self.mobilite_envoyer(
            Methode::Put,
            &format!("/stages/dossiers/{id}/mobilite/pieces/{code}"),
            b,
        )
        .await
    }

    pub async fn stages_contacts_urgence(
        &self,
        id: Uuid,
        b: &ContactsUrgenceBody,
    ) -> Result<(), ApiError> {
        self.mobilite_envoyer(
            Methode::Put,
            &format!("/stages/dossiers/{id}/mobilite/contacts"),
            b,
        )
        .await
    }

    pub async fn stages_depart_mobilite(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/stages/dossiers/{id}/mobilite/depart"),
                None,
            )
            .await?;
        Ok(())
    }

    pub async fn stages_organisme_etranger(
        &self,
        id: Uuid,
        b: &OrganismeEtrangerBody,
    ) -> Result<(), ApiError> {
        self.mobilite_envoyer(
            Methode::Put,
            &format!("/stages/organismes/{id}/etranger"),
            b,
        )
        .await
    }
}
