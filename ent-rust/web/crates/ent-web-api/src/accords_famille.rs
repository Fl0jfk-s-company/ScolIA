//! Autorisations et consentements de la famille (socle 18) : `GET /accords/mes`, `POST /accords/decider`,
//! `POST /accords/retirer`. Le décideur ne voit que sa propre décision ; le serveur juge sa qualité.

use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MonUsageAccord {
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub ma_decision: Option<bool>,
    #[serde(default)]
    pub a_renouveler: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TraductionAccord {
    pub langue: String,
    pub texte: String,
}

/// Demande de signature d'un accord (`POST /accords/signature/preparer`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DemandeSignatureAccord {
    #[serde(default)]
    pub demande_id: Option<Uuid>,
    #[serde(default)]
    pub signataire_id: Option<Uuid>,
    #[serde(default)]
    pub modes: Vec<String>,
    #[serde(default)]
    pub signee: bool,
    #[serde(default)]
    pub enregistree: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct MonAccordFamille {
    pub objet_code: String,
    pub libelle: String,
    #[serde(default)]
    pub texte: String,
    #[serde(default)]
    pub usages: Vec<MonUsageAccord>,
    #[serde(default)]
    pub preuve_min: String,
    /// Traductions saisies par l'établissement ; `texte` (français) fait foi.
    #[serde(default)]
    pub traductions: Vec<TraductionAccord>,
    #[serde(default)]
    pub langue_preferee: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccordsDuSujet {
    pub eleve_id: Option<Uuid>,
    #[serde(default)]
    pub prenom: String,
    #[serde(default)]
    pub accords: Vec<MonAccordFamille>,
}

impl ApiClient {
    /// `POST /accords/mes/signaler` : `nature` vaut `erreur` ou `refus`.
    pub async fn accords_signaler(
        &self,
        objet_code: &str,
        eleve_id: Option<Uuid>,
        nature: &str,
    ) -> Result<(), ApiError> {
        let corps =
            serde_json::json!({ "objet_code": objet_code, "eleve_id": eleve_id, "nature": nature });
        self.appel::<serde_json::Value>(Methode::Post, "/accords/mes/signaler", Some(corps))
            .await
            .map(|_| ())
    }

    pub async fn mes_accords(&self) -> Result<Vec<AccordsDuSujet>, ApiError> {
        self.appel(Methode::Get, "/accords/mes", None).await
    }

    pub async fn decider_accord(
        &self,
        objet_code: &str,
        eleve_id: Option<Uuid>,
        usages: &[(String, bool)],
    ) -> Result<(), ApiError> {
        let usages: Vec<_> = usages
            .iter()
            .map(|(code, accorde)| serde_json::json!({ "code": code, "accorde": accorde }))
            .collect();
        let corps =
            serde_json::json!({ "objet_code": objet_code, "eleve_id": eleve_id, "usages": usages });
        self.appel::<serde_json::Value>(Methode::Post, "/accords/decider", Some(corps))
            .await
            .map(|_| ())
    }

    /// Prépare le document à signer avec mes réponses (un refus complet est enregistré sans signature).
    pub async fn preparer_signature_accord(
        &self,
        objet_code: &str,
        eleve_id: Option<Uuid>,
        usages: &[(String, bool)],
    ) -> Result<DemandeSignatureAccord, ApiError> {
        let usages: Vec<_> = usages
            .iter()
            .map(|(code, accorde)| serde_json::json!({ "code": code, "accorde": accorde }))
            .collect();
        let corps =
            serde_json::json!({ "objet_code": objet_code, "eleve_id": eleve_id, "usages": usages });
        self.appel(Methode::Post, "/accords/signature/preparer", Some(corps))
            .await
    }

    pub async fn conclure_signature_accord(&self, demande_id: Uuid) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "demande_id": demande_id });
        self.appel::<serde_json::Value>(Methode::Post, "/accords/signature/conclure", Some(corps))
            .await
            .map(|_| ())
    }
}
