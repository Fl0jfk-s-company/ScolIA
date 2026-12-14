//! Internat (socle 41, lot I8) : gestes de rentrée, répartition proposée, reconductions, clôture d'année.
//! Routes d'`ent-api/src/internat_rentree.rs`. Le serveur décide des droits et refuse une reconduction ou une clôture
//! sans `confirmer: true` ; l'écran demande une confirmation avant chaque geste.

use ent_types::internat_rentree::{
    AcceptationChambreDto, AffectationRentreeDto, ClotureDto, ClotureSaisieDto, ReconductibleDto,
    ReconductionSaisieDto, RepartitionDemandeDto, RepartitionDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/rentree/reconductions?annee_id=`.
    pub async fn internat_reconductibles(
        &self,
        annee_id: Uuid,
    ) -> Result<Vec<ReconductibleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/rentree/reconductions?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// `POST /internat/rentree/reconductions` : reconduit un interne dans sa chambre (confirmation explicite).
    pub async fn internat_reconduire(
        &self,
        saisie: &ReconductionSaisieDto,
    ) -> Result<AffectationRentreeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/rentree/reconductions",
            Some(corps(saisie)?),
        )
        .await
    }

    /// `POST /internat/rentree/repartition` : propose une répartition (n'écrit rien).
    pub async fn internat_repartition(
        &self,
        demande: &RepartitionDemandeDto,
    ) -> Result<RepartitionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/rentree/repartition",
            Some(corps(demande)?),
        )
        .await
    }

    /// `POST /internat/rentree/repartition/chambres/{id}/accepter` : accepte la chambre proposée.
    pub async fn internat_accepter_chambre(
        &self,
        chambre_id: Uuid,
        saisie: &AcceptationChambreDto,
    ) -> Result<Vec<AffectationRentreeDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/rentree/repartition/chambres/{chambre_id}/accepter"),
            Some(corps(saisie)?),
        )
        .await
    }

    /// `POST /internat/rentree/cloture` : clôture l'année de l'internat (confirmation explicite).
    pub async fn internat_cloturer_annee(
        &self,
        saisie: &ClotureSaisieDto,
    ) -> Result<ClotureDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/rentree/cloture",
            Some(corps(saisie)?),
        )
        .await
    }
}
