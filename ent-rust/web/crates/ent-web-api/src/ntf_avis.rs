//! « Ce que j'ai reçu » (socle 8, lots N8 et N14) : mes avis, l'accusé de prise de connaissance et « pourquoi ». Miroir de
//! `ent-db/src/ntf/acces.rs` ; jamais le contenu d'un message, seulement l'avis et son état pour moi.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AvisRecu {
    pub avis_id: Uuid,
    pub libelle: String,
    #[serde(default)]
    pub statut: String,
    #[serde(default)]
    pub annule: bool,
    #[serde(default)]
    pub remis_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub ouvert_le: Option<DateTime<Utc>>,
    /// Un geste « J'ai pris connaissance » est attendu et pas encore fait.
    #[serde(default)]
    pub accuse_attendu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CanalAvis {
    pub canal: String,
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PourquoiAvis {
    pub libelle: String,
    pub raison: String,
    #[serde(default)]
    pub canaux: Vec<CanalAvis>,
}

impl ApiClient {
    /// `GET /notifications/avis`.
    pub async fn mes_avis(&self) -> Result<Vec<AvisRecu>, ApiError> {
        self.appel(Methode::Get, "/notifications/avis", None).await
    }

    /// `POST /notifications/avis/{id}/accuser` : geste explicite, jamais déduit d'une ouverture.
    pub async fn accuser_avis(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/notifications/avis/{id}/accuser"),
            None,
        )
        .await
    }

    /// `GET /notifications/avis/{id}/pourquoi`.
    pub async fn pourquoi_avis(&self, id: Uuid) -> Result<PourquoiAvis, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/notifications/avis/{id}/pourquoi"),
            None,
        )
        .await
    }
}
