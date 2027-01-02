//! CDI (socle 45, lot BIB5) : périodiques, abonnements et bulletinage.

use ent_types::cdi_periodiques::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn cdi_abonnements(&self) -> Result<Vec<AbonnementCdiDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/abonnements", None).await
    }

    pub async fn cdi_creer_abonnement(
        &self,
        a: &NouvelAbonnementCdi,
    ) -> Result<AbonnementCdiDto, ApiError> {
        self.appel(Methode::Post, "/cdi/abonnements", corps(a)?)
            .await
    }

    pub async fn cdi_decider_abonnement(
        &self,
        id: Uuid,
        d: &DecisionAbonnementCdi,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/abonnements/{id}/decision"),
            corps(d)?,
        )
        .await
    }

    pub async fn cdi_numeros(&self, abonnement: Uuid) -> Result<Vec<NumeroCdiDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/abonnements/{abonnement}/numeros"),
            None,
        )
        .await
    }

    pub async fn cdi_ajouter_numero(
        &self,
        abonnement: Uuid,
        n: &AjoutNumeroCdi,
    ) -> Result<NumeroCdiDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/abonnements/{abonnement}/numeros"),
            corps(n)?,
        )
        .await
    }

    pub async fn cdi_numeros_a_traiter(&self) -> Result<Vec<NumeroCdiDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/numeros/a-traiter", None)
            .await
    }

    pub async fn cdi_articles(
        &self,
        numero: Uuid,
    ) -> Result<Vec<ent_types::cdi_periodiques::ArticleCdiDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/numeros/{numero}/articles"),
            None,
        )
        .await
    }

    pub async fn cdi_ajouter_article(
        &self,
        numero: Uuid,
        b: &ent_types::cdi_periodiques::ArticleCdiBody,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/cdi/numeros/{numero}/articles"),
            Some(corps),
        )
        .await
    }

    pub async fn cdi_bulletiner(
        &self,
        id: Uuid,
        b: &BulletinageCdi,
    ) -> Result<ResultatBulletinageCdi, ApiError> {
        self.appel(Methode::Post, &format!("/cdi/numeros/{id}"), corps(b)?)
            .await
    }
}
