//! « Qui a consenti » et saisie d'une réponse reçue sur papier ou au guichet (socle 18, FO3), côté secrétariat.
//! Aucune règle ici : le serveur décide des droits, des qualités et des dates.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DecisionSuivieDto {
    pub usage_code: String,
    pub accorde: bool,
    pub canal: String,
    pub decide_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DecideurSuiviDto {
    #[serde(default)]
    pub user_id: Option<Uuid>,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub decisions: Vec<DecisionSuivieDto>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct UsageSuiviDto {
    pub code: String,
    pub libelle: String,
    pub verdict: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SuiviEleveDto {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    #[serde(default)]
    pub decide_seul: bool,
    #[serde(default)]
    pub version: Option<i32>,
    #[serde(default)]
    pub saisie_possible: bool,
    pub usages: Vec<UsageSuiviDto>,
    pub decideurs: Vec<DecideurSuiviDto>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct UsageObjetDto {
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub mission: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VerdictEleveDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub verdict: String,
}

/// Ce que l'agent recopie.
#[derive(Clone, Debug, PartialEq)]
pub struct SaisieAgentCorps {
    pub objet_code: String,
    pub eleve_id: Uuid,
    pub decideur_user_id: Uuid,
    pub canal: String,
    pub date_signature: Option<String>,
    pub version_vue: i32,
    pub usages: Vec<(String, bool)>,
}

impl ApiClient {
    pub async fn accords_usages_objet(&self, code: &str) -> Result<Vec<UsageObjetDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accords/objets/{code}/usages"),
            None,
        )
        .await
    }

    /// Grille d'une classe pour un accord et un usage.
    pub async fn accords_grille_classe(
        &self,
        classe_id: Uuid,
        objet: &str,
        usage: &str,
    ) -> Result<Vec<VerdictEleveDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/classes/{classe_id}/autorisations?objet={objet}&usage={usage}"),
            None,
        )
        .await
    }

    pub async fn accords_suivi_eleve(
        &self,
        code: &str,
        eleve_id: Uuid,
    ) -> Result<SuiviEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accords/objets/{code}/eleves/{eleve_id}/suivi"),
            None,
        )
        .await
    }

    pub async fn accords_saisir(&self, s: &SaisieAgentCorps) -> Result<(), ApiError> {
        let usages: Vec<_> = s
            .usages
            .iter()
            .map(|(code, accorde)| serde_json::json!({ "code": code, "accorde": accorde }))
            .collect();
        let corps = serde_json::json!({
            "objet_code": s.objet_code,
            "eleve_id": s.eleve_id,
            "decideur_user_id": s.decideur_user_id,
            "canal": s.canal,
            "date_signature": s.date_signature,
            "version_vue": s.version_vue,
            "usages": usages,
        });
        self.appel::<serde_json::Value>(Methode::Post, "/accords/saisie", Some(corps))
            .await
            .map(|_| ())
    }
}
