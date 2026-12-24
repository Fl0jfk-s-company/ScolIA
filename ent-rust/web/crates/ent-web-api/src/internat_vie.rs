//! Internat (socle 41, lot I4) : liaison codée entre la nuit et le jour, événements de nuit.
//! Routes d'`ent-api/src/internat_vie.rs`. Aucune donnée de santé (R-IT6) : le serveur refuse les
//! catégories de santé, masque le texte libre à la vie scolaire de jour et décide des droits.

use chrono::NaiveDate;
use ent_types::internat_vie::{
    ComplementSaisieDto, EvenementDto, EvenementSaisieDto, LiaisonCodeDto, LiaisonDto,
    LiaisonGesteDto, LiaisonSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/liaison-codes` : codes de liaison actifs de l'établissement.
    pub async fn codes_liaison_internat(&self) -> Result<Vec<LiaisonCodeDto>, ApiError> {
        self.appel(Methode::Get, "/internat/liaison-codes", None)
            .await
    }

    /// `GET /internat/nuits/{nuit}/liaison`.
    pub async fn liaison_nuit_internat(
        &self,
        nuit: NaiveDate,
    ) -> Result<Vec<LiaisonDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/nuits/{nuit}/liaison"),
            None,
        )
        .await
    }

    /// `POST /internat/liaison`.
    pub async fn ecrire_liaison_internat(
        &self,
        body: &LiaisonSaisieDto,
    ) -> Result<LiaisonDto, ApiError> {
        self.appel(Methode::Post, "/internat/liaison", Some(corps(body)?))
            .await
    }

    /// `POST /internat/liaison/{id}/geste` (`masquer` avec motif, `a_revoir`, `lever_a_revoir`,
    /// `signaler_pp`).
    pub async fn geste_liaison_internat(
        &self,
        fait: Uuid,
        body: &LiaisonGesteDto,
    ) -> Result<LiaisonDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/liaison/{fait}/geste"),
            Some(corps(body)?),
        )
        .await
    }

    /// `GET /internat/nuits/{nuit}/evenements`.
    pub async fn evenements_nuit_internat(
        &self,
        nuit: NaiveDate,
    ) -> Result<Vec<EvenementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/nuits/{nuit}/evenements"),
            None,
        )
        .await
    }

    /// `POST /internat/evenements`.
    pub async fn declarer_evenement_internat(
        &self,
        body: &EvenementSaisieDto,
    ) -> Result<EvenementDto, ApiError> {
        self.appel(Methode::Post, "/internat/evenements", Some(corps(body)?))
            .await
    }

    /// `POST /internat/evenements/{id}/complement` : ajout seul, jamais de modification.
    pub async fn completer_evenement_internat(
        &self,
        evenement: Uuid,
        body: &ComplementSaisieDto,
    ) -> Result<EvenementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/evenements/{evenement}/complement"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /internat/evenements/{id}/transmission` : transmis à la discipline (socle 13).
    pub async fn transmettre_evenement_internat(
        &self,
        evenement: Uuid,
    ) -> Result<EvenementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/evenements/{evenement}/transmission"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /internat/evenements/{id}/intervention` : demande d'intervention.
    pub async fn demander_intervention_internat(
        &self,
        evenement: Uuid,
    ) -> Result<EvenementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/evenements/{evenement}/intervention"),
            Some(serde_json::json!({})),
        )
        .await
    }
}
