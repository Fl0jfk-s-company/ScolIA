//! Préparation de rentrée (socle 44, lot RM8) : routes `/materiel/rentree*` d'`ent-api`. Les droits sont vérifiés par le
//! serveur.

use ent_types::materiel_rentree::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn rentree_tableau(
        &self,
        annee: Option<Uuid>,
    ) -> Result<RentreeTableauDto, ApiError> {
        let chemin = annee.map_or_else(
            || "/materiel/rentree".to_string(),
            |a| format!("/materiel/rentree?annee_id={a}"),
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn rentree_regler(&self, s: &RentreeReglageDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/materiel/rentree/reglage", Some(corps(s)?))
            .await
    }

    pub async fn rentree_besoin_creer(&self, s: &RentreeBesoinSaisieDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/materiel/rentree/besoins", Some(corps(s)?))
            .await
    }

    pub async fn rentree_besoin_modifier(
        &self,
        id: Uuid,
        s: &RentreeBesoinModifDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/rentree/besoins/{id}"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn rentree_tache_creer(&self, s: &RentreeTacheSaisieDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/materiel/rentree/taches", Some(corps(s)?))
            .await
    }

    pub async fn rentree_preparer(&self, s: &RentreePreparerDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/rentree/taches/preparer",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn rentree_tache_fait(&self, id: Uuid, s: &RentreeFaitDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/rentree/taches/{id}/fait"),
            Some(corps(s)?),
        )
        .await
    }
}
