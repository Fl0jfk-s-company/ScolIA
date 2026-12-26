//! Manuels scolaires (socle 45, lot BIB8) : routes `/cdi/manuels/*` d'`ent-api`.

use ent_types::cdi_manuels::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn cdi_manuels(&self) -> Result<ReferenceManuelsDto, ApiError> {
        self.appel(Methode::Get, "/cdi/manuels", None).await
    }

    pub async fn cdi_ajouter_titre_manuel(&self, n: &NouveauTitreManuel) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, "/cdi/manuels/titres", corps(n)?)
            .await
    }

    pub async fn cdi_retirer_titre_manuel(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/manuels/titres/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_manuels_classe(&self, id: Uuid) -> Result<ClasseDistributionDto, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/manuels/classes/{id}"), None)
            .await
    }

    pub async fn cdi_remettre_manuel(&self, m: &RemettreManuel) -> Result<String, ApiError> {
        self.appel(Methode::Post, "/cdi/manuels/remises", corps(m)?)
            .await
    }

    pub async fn cdi_rendre_manuel(&self, m: &RendreManuel) -> Result<bool, ApiError> {
        self.appel(Methode::Post, "/cdi/manuels/retours", corps(m)?)
            .await
    }

    pub async fn cdi_manuel_non_rendu(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/manuels/remises/{id}/non-rendu"),
            None,
        )
        .await
    }

    pub async fn cdi_suites_manuels(&self) -> Result<Vec<SuiteManuelDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/manuels/suites", None).await
    }

    pub async fn cdi_classer_manuel(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/manuels/remises/{id}/classement"),
            None,
        )
        .await
    }
}
