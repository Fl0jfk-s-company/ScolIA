//! Projets de l'année (socle 22, C3) : EPI, accompagnement personnalisé, parcours… Routes `/competences/projets*`.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Projet {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    pub thematique: Option<String>,
    pub intitule: String,
    pub description: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub cours_ids: Vec<Uuid>,
}

/// Projet d'un élève, avec son appréciation (CMP-145).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ProjetEleve {
    #[serde(flatten)]
    pub projet: Projet,
    pub rattachement_id: Uuid,
    pub appreciation: Option<String>,
}

#[derive(Debug, Serialize)]
struct Appreciation<'a> {
    eleve_id: Uuid,
    rattachement_id: Uuid,
    appreciation: &'a str,
}

#[derive(Debug, Clone, Serialize)]
pub struct NouveauProjet {
    pub annee_id: Uuid,
    pub nature: String,
    pub thematique: Option<String>,
    pub intitule: String,
    pub description: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub cours_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rattachement {
    pub projet_id: Uuid,
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Serialize)]
struct Cloture {
    au: NaiveDate,
}

fn corps<T: Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn proj_annee(&self, annee: Uuid) -> Result<Vec<Projet>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/projets?annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn proj_apprecier(
        &self,
        eleve_id: Uuid,
        rattachement_id: Uuid,
        appreciation: &str,
    ) -> Result<(), ApiError> {
        let a = Appreciation {
            eleve_id,
            rattachement_id,
            appreciation,
        };
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/competences/projets/appreciations",
            corps(&a)?,
        )
        .await
        .map(|_| ())
    }

    pub async fn proj_eleve(&self, eleve: Uuid) -> Result<Vec<ProjetEleve>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/eleves/{eleve}/projets"),
            None,
        )
        .await
    }

    pub async fn proj_declarer(&self, p: &NouveauProjet) -> Result<Projet, ApiError> {
        self.appel(Methode::Post, "/competences/projets", corps(p)?)
            .await
    }

    pub async fn proj_clore(&self, id: Uuid, au: NaiveDate) -> Result<Projet, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/competences/projets/{id}/cloture"),
            corps(&Cloture { au })?,
        )
        .await
    }

    pub async fn proj_rattacher(&self, r: &Rattachement) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/competences/projets/eleves", corps(r)?)
            .await
            .map(|_| ())
    }
}
