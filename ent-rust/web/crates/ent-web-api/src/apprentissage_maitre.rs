//! Lien du maître d'apprentissage (socle 51, lots PBA9 et PBA11) : `/apprentissage/maitre/{jeton}*` d'`ent-api`,
//! **sans session**. Le jeton tient lieu d'identité ; le serveur juge tout.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccueilMaitreApi {
    pub etablissement: String,
    pub apprenti: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneSemaineApi {
    pub jour: NaiveDate,
    pub periode: String,
    pub minutes_manquees: i32,
    pub justifiee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SemaineMaitreApi {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub lignes: Vec<LigneSemaineApi>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VisiteMaitreApi {
    pub id: Uuid,
    pub prevue_le: DateTime<Utc>,
    pub lieu: Option<String>,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EntretienMaitreApi {
    pub id: Uuid,
    pub tenu_le: NaiveDate,
    pub compte_rendu: String,
    pub etat: String,
    pub signe_maitre_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneLivretMaitreApi {
    pub element_code: String,
    pub element_libelle: String,
    pub observe_le: NaiveDate,
    pub role: String,
    pub appreciation: String,
    pub niveau: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisieLivretMaitre {
    pub element_code: String,
    pub element_libelle: String,
    pub observe_le: NaiveDate,
    pub appreciation: String,
    pub niveau: Option<i16>,
}

/// Exclusion temporaire ou fermeture du centre, telle qu'elle est portée à l'employeur.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InfoEmployeurApi {
    pub nature: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub motif: Option<String>,
}

fn chemin(jeton: &str, suite: &str) -> String {
    format!("/apprentissage/maitre/{jeton}{suite}")
}

impl ApiClient {
    pub async fn maitre_accueil(&self, jeton: &str) -> Result<AccueilMaitreApi, ApiError> {
        self.appel(Methode::Get, &chemin(jeton, ""), None).await
    }

    pub async fn maitre_assiduite(&self, jeton: &str) -> Result<Vec<SemaineMaitreApi>, ApiError> {
        self.appel(Methode::Get, &chemin(jeton, "/assiduite"), None)
            .await
    }

    pub async fn maitre_informations(
        &self,
        jeton: &str,
    ) -> Result<Vec<InfoEmployeurApi>, ApiError> {
        self.appel(Methode::Get, &chemin(jeton, "/informations"), None)
            .await
    }

    pub async fn maitre_attester(
        &self,
        jeton: &str,
        du: NaiveDate,
        au: NaiveDate,
        texte: &str,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &chemin(jeton, "/attestations"),
                Some(serde_json::json!({ "du": du, "au": au, "texte": texte })),
            )
            .await?;
        Ok(())
    }

    pub async fn maitre_visites(&self, jeton: &str) -> Result<Vec<VisiteMaitreApi>, ApiError> {
        self.appel(Methode::Get, &chemin(jeton, "/visites"), None)
            .await
    }

    pub async fn maitre_confirmer_visite(&self, jeton: &str, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &chemin(jeton, &format!("/visites/{id}/confirmer")),
                None,
            )
            .await?;
        Ok(())
    }

    pub async fn maitre_entretiens(
        &self,
        jeton: &str,
    ) -> Result<Vec<EntretienMaitreApi>, ApiError> {
        self.appel(Methode::Get, &chemin(jeton, "/entretiens"), None)
            .await
    }

    pub async fn maitre_signer_entretien(&self, jeton: &str, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &chemin(jeton, &format!("/entretiens/{id}/signer")),
                None,
            )
            .await?;
        Ok(())
    }

    pub async fn maitre_livret(&self, jeton: &str) -> Result<Vec<LigneLivretMaitreApi>, ApiError> {
        self.appel(Methode::Get, &chemin(jeton, "/livret"), None)
            .await
    }

    pub async fn maitre_completer_livret(
        &self,
        jeton: &str,
        saisie: &SaisieLivretMaitre,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self
            .appel(Methode::Post, &chemin(jeton, "/livret"), Some(corps))
            .await?;
        Ok(())
    }
}
