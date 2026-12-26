//! Registre des accidents d'élèves (socle 34) : routes d'`ent-api/src/sante_accidents.rs`. Le serveur vérifie le
//! module santé et les droits, et trace chaque lecture.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccidentEleve {
    pub accident_id: Uuid,
    pub version: i32,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub survenu_le: DateTime<Utc>,
    pub lieu: String,
    pub circonstances: String,
    pub soins: Vec<String>,
    pub temoins: String,
    pub suite: String,
    pub complement: String,
    pub declaration: String,
    pub declaration_le: Option<NaiveDate>,
    pub declaration_reference: Option<String>,
    pub annule: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisieAccidentEleve {
    pub eleve_id: Uuid,
    pub survenu_le: DateTime<Utc>,
    pub lieu: String,
    pub circonstances: String,
    pub soins: Vec<String>,
    pub temoins: String,
    pub suite: String,
    pub complement: String,
    pub declaration: String,
    pub declaration_le: Option<NaiveDate>,
    pub declaration_reference: Option<String>,
}

fn periode(chemin: &str, du: Option<NaiveDate>, au: Option<NaiveDate>) -> String {
    let q: Vec<String> = [du.map(|d| format!("du={d}")), au.map(|a| format!("au={a}"))]
        .into_iter()
        .flatten()
        .collect();
    if q.is_empty() {
        chemin.to_string()
    } else {
        format!("{chemin}?{}", q.join("&"))
    }
}

impl ApiClient {
    pub async fn accidents_eleves(
        &self,
        du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<Vec<AccidentEleve>, ApiError> {
        self.appel(Methode::Get, &periode("/sante/accidents", du, au), None)
            .await
    }

    pub async fn accident_declarer(&self, s: &SaisieAccidentEleve) -> Result<(), ApiError> {
        let corps = serde_json::to_value(s).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/sante/accidents", Some(corps))
            .await
    }

    pub async fn accident_corriger(
        &self,
        accident: Uuid,
        version: i32,
        annule: bool,
        fiche: &SaisieAccidentEleve,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "version": version, "annule": annule, "fiche": fiche });
        self.appel(
            Methode::Post,
            &format!("/sante/accidents/{accident}/versions"),
            Some(corps),
        )
        .await
    }

    /// Export CSV du registre (lecture tracée par le serveur).
    pub async fn accidents_export(
        &self,
        du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&periode("/sante/accidents/export", du, au)),
            self.auth(),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }
}
