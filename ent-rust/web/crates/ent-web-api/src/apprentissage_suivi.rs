//! Apprentissage (socle 51, lots PBA9 et PBA10) : `/apprentissage/*` d'`ent-api`. Le serveur juge les droits
//! (`apprentissage.livret`, `apprentissage.derogations`) et toutes les règles ; ce client ne fait que transporter.
//! L'avis d'aptitude ne porte jamais de contenu médical : seulement des dates.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AlerteApprentissage {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub a: DateTime<Utc>,
    pub nature: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DerogationTravaux {
    pub id: Uuid,
    pub lieu_libelle: String,
    pub declaree_le: NaiveDate,
    pub echeance: NaiveDate,
    pub retiree_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EcheanceDerogation {
    pub id: Uuid,
    pub lieu_libelle: String,
    pub echeance: NaiveDate,
    pub jours_restants: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReferentApprentissage {
    pub id: Uuid,
    pub nature: String,
    pub personne_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

impl ApiClient {
    pub async fn apprentissage_alertes(&self) -> Result<Vec<AlerteApprentissage>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/alertes", None)
            .await
    }

    pub async fn apprentissage_traiter_alerte(
        &self,
        alerte: Uuid,
        traitement: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/alertes/{alerte}/traiter"),
            Some(serde_json::json!({ "traitement": traitement })),
        )
        .await
    }

    pub async fn apprentissage_derogations(&self) -> Result<Vec<DerogationTravaux>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/derogations", None)
            .await
    }

    pub async fn apprentissage_echeances(
        &self,
        horizon: i64,
    ) -> Result<Vec<EcheanceDerogation>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/derogations/echeances?horizon={horizon}"),
            None,
        )
        .await
    }

    pub async fn apprentissage_retirer_derogation(
        &self,
        derogation: Uuid,
        le: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/derogations/{derogation}/retirer"),
            Some(serde_json::json!({ "le": le })),
        )
        .await
    }

    pub async fn apprentissage_referents(&self) -> Result<Vec<ReferentApprentissage>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/referents", None)
            .await
    }
}
