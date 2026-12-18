//! Cahier de textes, lot C10 : exercices à correction automatique, **côté élève** (passation). Routes
//! `/cahier/c10/travaux/{travail}/passation`, `…/exercices/{exercice}/tentatives`, `/cahier/c10/tentatives/{id}…` d'`ent-api` ;
//! types d'`ent-types::cahier_c10`. Le sujet servi ne porte jamais le corrigé (R-C31) ; la correction est faite par le serveur.

use ent_types::cahier_c10::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /cahier/c10/travaux/{travail}/passation` : exercices du travail et situation de l'élève.
    pub async fn c10_passation(&self, travail: Uuid) -> Result<Vec<ExerciceEleveDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cahier/c10/travaux/{travail}/passation"),
            None,
        )
        .await
    }

    /// `POST …/exercices/{exercice}/tentatives` : commence ou **reprend** la tentative ouverte (le jeton d'appareil
    /// passe à cet appareil ; l'ancien ne peut plus enregistrer).
    pub async fn c10_commencer(
        &self,
        travail: Uuid,
        exercice: Uuid,
        appareil: Uuid,
    ) -> Result<TentativeEleveDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cahier/c10/travaux/{travail}/exercices/{exercice}/tentatives"),
            corps(&AppareilBody { appareil })?,
        )
        .await
    }

    /// `GET /cahier/c10/tentatives/{id}` : la tentative (sujet, réponses, corrections permises à cet instant).
    pub async fn c10_tentative(&self, id: Uuid) -> Result<TentativeEleveDto, ApiError> {
        self.appel(Methode::Get, &format!("/cahier/c10/tentatives/{id}"), None)
            .await
    }

    /// `PUT /cahier/c10/tentatives/{id}/reponses/{question}` : enregistre la réponse à une question (remplace la précédente).
    pub async fn c10_repondre(
        &self,
        id: Uuid,
        question: Uuid,
        reponse: &ReponseBody,
    ) -> Result<ReponseEnregistreeDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/cahier/c10/tentatives/{id}/reponses/{question}"),
            corps(reponse)?,
        )
        .await
    }

    /// `POST /cahier/c10/tentatives/{id}/terminer` : remet la tentative (définitif).
    pub async fn c10_terminer(
        &self,
        id: Uuid,
        appareil: Uuid,
    ) -> Result<TentativeEleveDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cahier/c10/tentatives/{id}/terminer"),
            corps(&AppareilBody { appareil })?,
        )
        .await
    }
}
