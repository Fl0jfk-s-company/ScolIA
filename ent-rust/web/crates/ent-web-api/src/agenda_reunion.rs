//! Réunions (socle 19, lot AG7) : routes `/agenda/reunions*` d'`ent-api/src/agenda_reunion.rs`.

use ent_types::agenda_reunion::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn reunions(&self) -> Result<ListeReunions, ApiError> {
        self.appel(Methode::Get, "/agenda/reunions", None).await
    }

    pub async fn reunion(&self, id: Uuid) -> Result<ReunionDetail, ApiError> {
        self.appel(Methode::Get, &format!("/agenda/reunions/{id}"), None)
            .await
    }

    pub async fn reunion_creer(&self, n: &NouvelleReunion) -> Result<ReunionDetail, ApiError> {
        self.appel(Methode::Post, "/agenda/reunions", Some(corps(n)?))
            .await
    }

    pub async fn reunion_ordre_du_jour(
        &self,
        id: Uuid,
        o: &OrdreDuJour,
    ) -> Result<ReunionDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/reunions/{id}/ordre-du-jour"),
            Some(corps(o)?),
        )
        .await
    }

    pub async fn reunion_convoquer(
        &self,
        id: Uuid,
        d: &DemandeConvocation,
    ) -> Result<ReunionDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/reunions/{id}/convoquer"),
            Some(corps(d)?),
        )
        .await
    }

    pub async fn reunion_relancer(&self, id: Uuid) -> Result<ReunionDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/reunions/{id}/relancer"),
            None,
        )
        .await
    }

    pub async fn reunion_delais(&self) -> Result<Vec<DelaiReunion>, ApiError> {
        self.appel(Methode::Get, "/agenda/reunion-delais", None)
            .await
    }

    pub async fn reunion_delai_regler(
        &self,
        d: &DelaiReunion,
    ) -> Result<Vec<DelaiReunion>, ApiError> {
        self.appel(Methode::Put, "/agenda/reunion-delais", Some(corps(d)?))
            .await
    }

    pub async fn reunion_emarger(&self, id: Uuid) -> Result<ReunionDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/reunions/{id}/emarger"),
            None,
        )
        .await
    }

    pub async fn reunion_presences(
        &self,
        id: Uuid,
        p: &SaisiePresences,
    ) -> Result<ReunionDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/reunions/{id}/presences"),
            Some(corps(p)?),
        )
        .await
    }

    pub async fn reunion_compte_rendu(
        &self,
        id: Uuid,
        c: &SaisieCompteRendu,
    ) -> Result<ReunionDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/reunions/{id}/compte-rendu"),
            Some(corps(c)?),
        )
        .await
    }

    pub async fn reunion_diffuser(
        &self,
        id: Uuid,
        d: &DiffusionCompteRendu,
    ) -> Result<ReunionDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/reunions/{id}/compte-rendu/diffuser"),
            Some(corps(d)?),
        )
        .await
    }

    pub async fn reunion_suite_ajouter(
        &self,
        id: Uuid,
        n: &NouvelleSuite,
    ) -> Result<ReunionDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/reunions/{id}/suites"),
            Some(corps(n)?),
        )
        .await
    }

    pub async fn reunion_suite_marquer(&self, suite: Uuid, faite: bool) -> Result<bool, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/reunion-suites/{suite}"),
            Some(corps(&MarquerSuite { faite })?),
        )
        .await
    }
}
