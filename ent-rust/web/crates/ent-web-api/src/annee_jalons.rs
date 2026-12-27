//! Calendrier de l'année : routes `/annee/jalons` d'`ent-api`.

use ent_types::annee_jalons::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/annee/jalons";

fn corps<T: serde::Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn jalons(&self, annee: Option<Uuid>) -> Result<CalendrierAnneeDto, ApiError> {
        let chemin = annee.map_or_else(|| BASE.to_string(), |a| format!("{BASE}?annee={a}"));
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn jalons_modeles(&self, annee: Uuid) -> Result<Vec<ModeleJalonDto>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/modeles?annee={annee}"), None)
            .await
    }

    pub async fn jalons_appliquer(
        &self,
        b: &AppliquerJalonsBody,
    ) -> Result<CalendrierAnneeDto, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/appliquer"), corps(b)?)
            .await
    }

    pub async fn jalon_enregistrer(
        &self,
        id: Option<Uuid>,
        b: &JalonBody,
    ) -> Result<CalendrierAnneeDto, ApiError> {
        match id {
            Some(id) => {
                self.appel(Methode::Put, &format!("{BASE}/{id}"), corps(b)?)
                    .await
            }
            None => self.appel(Methode::Post, BASE, corps(b)?).await,
        }
    }

    pub async fn jalon_fait(&self, id: Uuid, fait: bool) -> Result<CalendrierAnneeDto, ApiError> {
        let geste = if fait { "fait" } else { "rouvrir" };
        self.appel(Methode::Post, &format!("{BASE}/{id}/{geste}"), None)
            .await
    }

    pub async fn jalon_etape_fait(
        &self,
        id: Uuid,
        rang: i32,
        fait: bool,
    ) -> Result<CalendrierAnneeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/{id}/etapes/{rang}/fait"),
            corps(&FaitBody { fait })?,
        )
        .await
    }

    pub async fn jalons_reconduire(
        &self,
        b: &ReconduireBody,
    ) -> Result<CalendrierAnneeDto, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/reconduire"), corps(b)?)
            .await
    }
}
