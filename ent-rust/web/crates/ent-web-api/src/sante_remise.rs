//! Famille et remise d'un élève présent à l'infirmerie (socle 34, lot S2b) : routes
//! `/sante/mouvements/{id}/famille…` et `/remise…`. Qui peut être appelé, qui peut emmener l'élève et les refus
//! sont jugés par le serveur.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Joignable {
    pub personne_id: Uuid,
    pub nom: String,
    pub relation: String,
    pub titulaire: bool,
    pub telephone: Option<String>,
    pub telephone_2: Option<String>,
    pub peut_recuperer: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PersonneInterditeSante {
    pub personne_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AppelFamilleVu {
    pub personne_id: Option<Uuid>,
    pub resultat: String,
    pub appele_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RemiseEleveVue {
    pub mode: String,
    pub remis_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FamilleRemise {
    pub majeur: bool,
    pub interne_ce_soir: bool,
    pub confidentiel: bool,
    pub joignables: Vec<Joignable>,
    pub interdites: Vec<PersonneInterditeSante>,
    pub interdiction_non_nominative: bool,
    pub appels: Vec<AppelFamilleVu>,
    pub rappel_demande: bool,
    pub presentations_refusees: i64,
    pub remise: Option<RemiseEleveVue>,
    pub consigne: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RemiseSaisie {
    pub mode: String,
    pub personne_id: Option<Uuid>,
    pub piece_controlee: bool,
    pub preuve: Option<String>,
    pub accord_majeur: bool,
}

impl ApiClient {
    pub async fn sante_famille_remise(&self, mouvement: Uuid) -> Result<FamilleRemise, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/sante/mouvements/{mouvement}/famille"),
            None,
        )
        .await
    }

    pub async fn sante_appeler_famille(
        &self,
        mouvement: Uuid,
        personne: Uuid,
        resultat: &str,
        accord_majeur: bool,
    ) -> Result<FamilleRemise, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/mouvements/{mouvement}/famille/appels"),
            Some(serde_json::json!({ "personne_id": personne, "resultat": resultat, "accord_majeur": accord_majeur })),
        )
        .await
    }

    /// « Merci de rappeler l'infirmerie ».
    pub async fn sante_demander_rappel(
        &self,
        mouvement: Uuid,
        accord_majeur: bool,
    ) -> Result<FamilleRemise, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/mouvements/{mouvement}/famille/rappel"),
            Some(serde_json::json!({ "accord_majeur": accord_majeur })),
        )
        .await
    }

    /// Information neutre de la famille (aucun motif).
    pub async fn sante_informer_famille(
        &self,
        mouvement: Uuid,
        accord_majeur: bool,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/sante/mouvements/{mouvement}/famille/information"),
            Some(serde_json::json!({ "accord_majeur": accord_majeur })),
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_remettre(
        &self,
        mouvement: Uuid,
        remise: &RemiseSaisie,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(remise).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/sante/mouvements/{mouvement}/remise"),
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    /// Une personne s'est présentée et ne peut pas emmener l'élève.
    pub async fn sante_refuser_presentation(
        &self,
        mouvement: Uuid,
        personne: Option<Uuid>,
        cause: &str,
    ) -> Result<String, ApiError> {
        let r: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/sante/mouvements/{mouvement}/remise/refus"),
                Some(serde_json::json!({ "personne_id": personne, "cause": cause })),
            )
            .await?;
        Ok(r["consigne"].as_str().unwrap_or_default().to_string())
    }
}
