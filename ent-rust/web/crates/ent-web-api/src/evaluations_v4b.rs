//! Évaluations, lot V4b « séances de rattrapage, sujets adaptés, partage avec l'AESH, conflits d'accompagnement »
//! (socle 21) : routes `/eva/v4b/*` d'`ent-api`, types d'`ent-types::evaluations_v4b`. Personnel seulement ; aucune note,
//! aucune donnée de santé ; droits et refus décidés par le serveur.

use chrono::NaiveDate;
use ent_types::evaluations_v4b::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST /eva/v4b/seances`.
    pub async fn eva4b_creer_seance(
        &self,
        b: &CreerSeanceRattrapageBody,
    ) -> Result<SeanceRattrapageDto, ApiError> {
        self.appel(Methode::Post, "/eva/v4b/seances", corps(b)?)
            .await
    }

    /// `GET /eva/v4b/seances?du=&au=`.
    pub async fn eva4b_seances(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SeanceRattrapageDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4b/seances?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /eva/v4b/seances/{id}`.
    pub async fn eva4b_seance(&self, id: Uuid) -> Result<SeanceDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/eva/v4b/seances/{id}"), None)
            .await
    }

    /// `POST /eva/v4b/seances/{id}/annuler`.
    pub async fn eva4b_annuler_seance(
        &self,
        id: Uuid,
        b: &AnnulerSeanceBody,
    ) -> Result<SeanceRattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4b/seances/{id}/annuler"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v4b/seances/{id}/inscriptions`.
    pub async fn eva4b_inscrire(
        &self,
        seance: Uuid,
        b: &InscrireBody,
    ) -> Result<SeanceDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4b/seances/{seance}/inscriptions"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v4b/inscriptions/{id}/retirer` (204).
    pub async fn eva4b_retirer_inscription(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4b/inscriptions/{id}/retirer"),
            None,
        )
        .await
    }

    /// `POST /eva/v4b/inscriptions/{id}/constat` (204) : le surveillant constate, sans note.
    pub async fn eva4b_constater(&self, id: Uuid, b: &ConstaterBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4b/inscriptions/{id}/constat"),
            corps(b)?,
        )
        .await
    }

    /// `GET /eva/v4b/evaluations/{id}/inscriptions` : côté professeur.
    pub async fn eva4b_inscriptions_evaluation(
        &self,
        evaluation: Uuid,
    ) -> Result<Vec<InscriptionProfesseurDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4b/evaluations/{evaluation}/inscriptions"),
            None,
        )
        .await
    }

    /// `POST /eva/v4b/evaluations/{id}/sujets`.
    pub async fn eva4b_deposer_sujet(
        &self,
        evaluation: Uuid,
        b: &DeposerSujetBody,
    ) -> Result<SujetDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4b/evaluations/{evaluation}/sujets"),
            corps(b)?,
        )
        .await
    }

    /// `GET /eva/v4b/evaluations/{id}/sujets`.
    pub async fn eva4b_sujets(&self, evaluation: Uuid) -> Result<Vec<SujetDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4b/evaluations/{evaluation}/sujets"),
            None,
        )
        .await
    }

    /// `POST /eva/v4b/sujets/{id}/retirer` (204).
    pub async fn eva4b_retirer_sujet(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4b/sujets/{id}/retirer"),
            None,
        )
        .await
    }

    /// `POST /eva/v4b/sujets/{id}/lien` : adresse signée courte, émise après contrôle des droits.
    pub async fn eva4b_lien_sujet(&self, id: Uuid) -> Result<LienSujetDto, ApiError> {
        self.appel(Methode::Post, &format!("/eva/v4b/sujets/{id}/lien"), None)
            .await
    }

    /// `GET /eva/v4b/aesh/sujets` : sujets partagés avec l'AESH connecté.
    pub async fn eva4b_sujets_aesh(&self) -> Result<Vec<SujetPartageAeshDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v4b/aesh/sujets", None).await
    }

    /// `GET /eva/v4b/evaluations/{id}/preparation`.
    pub async fn eva4b_preparation(&self, evaluation: Uuid) -> Result<PreparationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4b/evaluations/{evaluation}/preparation"),
            None,
        )
        .await
    }

    /// `GET /eva/v4b/rappels-sujets-adaptes` (la veille : des nombres, jamais un nom).
    pub async fn eva4b_rappels(&self) -> Result<Vec<RappelSujetAdapteDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v4b/rappels-sujets-adaptes", None)
            .await
    }

    /// `GET /eva/v4b/conflits-accompagnement?du=&au=`.
    pub async fn eva4b_conflits(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ConflitAccompagnementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4b/conflits-accompagnement?du={du}&au={au}"),
            None,
        )
        .await
    }
}

impl ApiClient {
    pub async fn eva4b_partages_possibles(
        &self,
        sujet: Uuid,
    ) -> Result<Vec<PartagePossibleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4b/sujets/{sujet}/partages"),
            None,
        )
        .await
    }

    pub async fn eva4b_partager(&self, sujet: Uuid, b: &PartagerSujetBody) -> Result<(), ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/eva/v4b/sujets/{sujet}/partages"),
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    pub async fn eva4b_retirer_partage(&self, partage: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/eva/v4b/partages/{partage}/retirer"),
            None,
        )
        .await
    }
}
