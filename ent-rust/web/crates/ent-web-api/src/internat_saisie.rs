//! Internat (socle 41, lots I4 et I5) : saisie de la liaison avec le jour et des événements de nuit.
//! Routes d'`ent-api/src/internat_vie.rs`. Le serveur décide des droits, de la portée et des élèves protégés ; il rappelle
//! par un avertissement de ne saisir aucune information de santé dans un texte libre.

use ent_types::internat_vie::{
    ComplementSaisieDto, EvenementDto, EvenementSaisieDto, LiaisonCodeDto, LiaisonDto,
    LiaisonGesteDto, LiaisonSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/liaison-codes` : les codes de liaison de l'établissement.
    pub async fn internat_codes_liaison(&self) -> Result<Vec<LiaisonCodeDto>, ApiError> {
        self.appel(Methode::Get, "/internat/liaison-codes", None)
            .await
    }

    /// `POST /internat/liaison` : écrit un fait de liaison.
    pub async fn internat_ecrire_liaison(
        &self,
        saisie: &LiaisonSaisieDto,
    ) -> Result<LiaisonDto, ApiError> {
        self.appel(Methode::Post, "/internat/liaison", Some(corps(saisie)?))
            .await
    }

    /// `POST /internat/liaison/{id}/geste` : masquer, à revoir, signaler au professeur principal.
    pub async fn internat_geste_liaison(
        &self,
        id: Uuid,
        geste: &LiaisonGesteDto,
    ) -> Result<LiaisonDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/liaison/{id}/geste"),
            Some(corps(geste)?),
        )
        .await
    }

    /// `POST /internat/evenements` : déclare un événement de nuit.
    pub async fn internat_declarer_evenement(
        &self,
        saisie: &EvenementSaisieDto,
    ) -> Result<EvenementDto, ApiError> {
        self.appel(Methode::Post, "/internat/evenements", Some(corps(saisie)?))
            .await
    }

    /// `POST /internat/evenements/{id}/complement` : ajoute un complément daté.
    pub async fn internat_completer_evenement(
        &self,
        id: Uuid,
        saisie: &ComplementSaisieDto,
    ) -> Result<EvenementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/evenements/{id}/complement"),
            Some(corps(saisie)?),
        )
        .await
    }

    /// `POST /internat/evenements/{id}/transmission` : transmet l'événement (13 h).
    pub async fn internat_transmettre_evenement(&self, id: Uuid) -> Result<EvenementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/evenements/{id}/transmission"),
            None,
        )
        .await
    }

    /// `POST /internat/evenements/{id}/famille` : prévient les familles des élèves concernés.
    pub async fn internat_prevenir_famille(&self, id: Uuid) -> Result<EvenementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/evenements/{id}/famille"),
            None,
        )
        .await
    }

    /// `POST /internat/evenements/{id}/intervention` : demande une intervention.
    pub async fn internat_demander_intervention(&self, id: Uuid) -> Result<EvenementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/evenements/{id}/intervention"),
            None,
        )
        .await
    }
}
