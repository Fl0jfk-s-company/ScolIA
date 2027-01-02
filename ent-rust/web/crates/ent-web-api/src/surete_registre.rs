//! Registre de sécurité (socle 14, AC5) : routes `/accueil/securite/*` d'`ent-api`.

use ent_types::accueil_securite::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn registre_securite(&self) -> Result<RegistreSecuriteDto, ApiError> {
        self.appel(Methode::Get, "/accueil/securite/registre", None)
            .await
    }

    pub async fn compte_rendu_securite(&self, alerte: Uuid) -> Result<CompteRenduDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accueil/securite/comptes-rendus/{alerte}"),
            None,
        )
        .await
    }

    pub async fn enregistrer_compte_rendu_securite(
        &self,
        alerte: Uuid,
        b: &CompteRenduSaisieDto,
    ) -> Result<CompteRenduDto, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/accueil/securite/comptes-rendus/{alerte}"),
            Some(corps),
        )
        .await
    }

    pub async fn valider_compte_rendu_securite(
        &self,
        alerte: Uuid,
    ) -> Result<CompteRenduDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/accueil/securite/comptes-rendus/{alerte}/valider"),
            None,
        )
        .await
    }

    pub async fn action_securite_faite(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/securite/actions/{id}/faite"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn exercices_surete(&self) -> Result<ExercicesDto, ApiError> {
        self.appel(Methode::Get, "/accueil/securite/exercices", None)
            .await
    }

    pub async fn planifier_exercice_surete(&self, b: &ExerciceSaisieDto) -> Result<(), ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel::<serde_json::Value>(Methode::Post, "/accueil/securite/exercices", Some(corps))
            .await
            .map(|_| ())
    }

    pub async fn prealables_exercice_surete(
        &self,
        id: Uuid,
        p: &PrealablesDto,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(p).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.geste_exercice(id, "prealables", Some(corps)).await
    }

    pub async fn lancer_exercice_surete(&self, id: Uuid) -> Result<(), ApiError> {
        self.geste_exercice(id, "lancer", None).await
    }

    pub async fn annuler_exercice_surete(&self, id: Uuid) -> Result<(), ApiError> {
        self.geste_exercice(id, "annuler", None).await
    }

    /// `geste` : `familles`, `constats` ou `transmission`.
    pub async fn texte_exercice_surete(
        &self,
        id: Uuid,
        geste: &str,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.geste_exercice(id, geste, Some(json!({ "texte": texte })))
            .await
    }

    async fn geste_exercice(
        &self,
        id: Uuid,
        geste: &str,
        corps: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/securite/exercices/{id}/{geste}"),
            corps,
        )
        .await
        .map(|_| ())
    }

    pub async fn regler_frequence_exercice(&self, kind: &str, mois: i32) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/accueil/securite/reglages",
            Some(json!({ "kind": kind, "frequence_mois": mois })),
        )
        .await
        .map(|_| ())
    }
}
