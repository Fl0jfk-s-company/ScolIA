//! Autorisations demandées aux familles (socle 18), côté direction : catalogue, activation, publication du texte.

use serde::Deserialize;
use serde_json::Value;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AutorisationCatalogue {
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VersionTexteAccord {
    pub numero: i32,
    pub texte: String,
    #[serde(default)]
    pub publiee_le: Option<String>,
    #[serde(default)]
    pub texte_relu_le: Option<String>,
    #[serde(default)]
    pub usages: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ObjetAutorisation {
    pub code: String,
    #[serde(default)]
    pub libelle: String,
    #[serde(default)]
    pub actif: bool,
    #[serde(default)]
    pub sujet_type: String,
    #[serde(default)]
    pub preuve_min: String,
    #[serde(default)]
    pub version_publiee: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TraductionsAccord {
    pub version: i32,
    pub texte_francais: String,
    #[serde(default)]
    pub traductions: Vec<crate::TraductionAccord>,
}

impl ApiClient {
    pub async fn accords_traductions(&self, code: &str) -> Result<TraductionsAccord, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accords/objets/{code}/traductions"),
            None,
        )
        .await
    }

    /// Texte vide : la traduction de cette langue est retirée.
    pub async fn accords_traduire(
        &self,
        code: &str,
        langue: &str,
        version_vue: i32,
        texte: &str,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "version_vue": version_vue, "texte": texte });
        self.appel::<Value>(
            Methode::Post,
            &format!("/accords/objets/{code}/traductions/{langue}"),
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    pub async fn accords_catalogue_etablissement(
        &self,
    ) -> Result<Vec<AutorisationCatalogue>, ApiError> {
        self.appel(Methode::Get, "/accords/catalogue", None).await
    }

    /// Objets déjà activés un jour (actifs ou non).
    pub async fn accords_objets_etablissement(&self) -> Result<Vec<ObjetAutorisation>, ApiError> {
        self.appel(Methode::Get, "/accords/objets", None).await
    }

    /// Nouveau brouillon (ou remplacement du brouillon) : le texte change, les usages couverts restent.
    pub async fn accords_rediger(
        &self,
        code: &str,
        texte: &str,
        usages: &[String],
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "texte": texte, "usages": usages, "nouveaux_usages": [] });
        self.appel::<Value>(
            Methode::Post,
            &format!("/accords/objets/{code}/versions"),
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    pub async fn accords_versions(&self, code: &str) -> Result<Vec<VersionTexteAccord>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accords/objets/{code}/versions"),
            None,
        )
        .await
    }

    pub async fn accords_activer(&self, code: &str) -> Result<(), ApiError> {
        self.geste_accord(format!("/accords/objets/{code}/activer"))
            .await
    }

    pub async fn accords_desactiver(&self, code: &str) -> Result<(), ApiError> {
        self.geste_accord(format!("/accords/objets/{code}/desactiver"))
            .await
    }

    /// `correction` : retouche de forme, les familles qui ont répondu ne sont pas resollicitées. Sinon le serveur
    /// retient une version de fond (elles le sont).
    pub async fn accords_publier(&self, code: &str, correction: bool) -> Result<(), ApiError> {
        let corps = if correction {
            serde_json::json!({ "changement": "forme" })
        } else {
            serde_json::json!({})
        };
        self.appel::<Value>(
            Methode::Post,
            &format!("/accords/objets/{code}/versions/publier"),
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    /// Un texte non relu n'autorise-t-il aucun usage ?
    pub async fn accords_exiger_relecture(&self) -> Result<bool, ApiError> {
        let v: serde_json::Value = self.appel(Methode::Get, "/accords/reglage", None).await?;
        Ok(v["exiger_relecture"].as_bool().unwrap_or(false))
    }

    pub async fn accords_regler_relecture(&self, exiger: bool) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "exiger_relecture": exiger });
        self.appel::<serde_json::Value>(Methode::Put, "/accords/reglage", Some(corps))
            .await
            .map(|_| ())
    }

    pub async fn accords_relire(&self, code: &str, numero: i32) -> Result<(), ApiError> {
        self.geste_accord(format!("/accords/objets/{code}/versions/{numero}/relire"))
            .await
    }

    /// Exige (ou non) la signature électronique des familles pour cette autorisation.
    pub async fn accords_regler_signature(&self, code: &str, exigee: bool) -> Result<(), ApiError> {
        self.appel::<Value>(
            Methode::Post,
            &format!("/accords/objets/{code}/signature"),
            Some(serde_json::json!({ "exigee": exigee })),
        )
        .await
        .map(|_| ())
    }

    async fn geste_accord(&self, chemin: String) -> Result<(), ApiError> {
        self.appel::<Value>(Methode::Post, &chemin, Some(serde_json::json!({})))
            .await
            .map(|_| ())
    }
}
