//! Inaptitudes à l'EPS (socle 34, lot S4, écrans SW4) : routes `/sante/inaptitudes…` et
//! `/sante/eleves/{id}/inaptitudes` d'`ent-api`, inchangées. Qui lit quoi (cercle de soins, professeur d'EPS de
//! l'élève, direction), la non-rétroactivité et l'avis du médecin sont décidés par le serveur. Les types du serveur
//! vivent dans `ent-db` : on en lit ici la forme JSON. Jamais de diagnostic : incapacités d'une liste fermée.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une inaptitude vue par son lecteur. Le cercle voit tout ; le professeur d'EPS ni l'origine ni l'avis ;
/// la direction ni les incapacités ni l'origine (champs absents, jamais devinés).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct InaptitudeEps {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub prenom: Option<String>,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub matiere: String,
    /// `totale` ou `partielle`.
    pub nature: String,
    /// Absent pour la direction.
    #[serde(default)]
    pub incapacites: Option<Vec<String>>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `a_venir`, `en_cours`, `terminee` ou `levee`.
    pub etat: String,
    /// `cercle`, `professeur` ou `direction`.
    #[serde(default)]
    pub lecture: String,
    #[serde(default)]
    pub remise_le: Option<NaiveDate>,
    #[serde(default)]
    pub origine: Option<String>,
    /// Reprise d'une dispense de la vie scolaire, à régulariser par un certificat.
    #[serde(default)]
    pub a_regulariser: Option<bool>,
    #[serde(default)]
    pub avis_demande: Option<bool>,
    #[serde(default)]
    pub avis_donne: Option<bool>,
}

/// Corps de `POST /sante/inaptitudes`. `remise_le` absent = aujourd'hui ; `remplace_id` : l'inaptitude remplacée.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SaisieInaptitude {
    pub eleve_id: Uuid,
    pub nature: String,
    pub incapacites: Vec<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub remise_le: Option<NaiveDate>,
    pub remplace_id: Option<Uuid>,
}

/// Réponse à l'enregistrement : la période passée écartée (D312-4) et l'avis demandé (R312-3) sont dits.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResultatInaptitudeEps {
    pub inaptitude: InaptitudeEps,
    #[serde(default)]
    pub periode_passee_ecartee: bool,
    #[serde(default)]
    pub avis_demande: bool,
}

impl ApiClient {
    /// `GET /sante/inaptitudes/annee` : inaptitudes de l'année scolaire (cercle de soins, ou direction sans
    /// les incapacités).
    pub async fn sante_inaptitudes_annee(&self) -> Result<Vec<InaptitudeEps>, ApiError> {
        self.appel(Methode::Get, "/sante/inaptitudes/annee", None)
            .await
    }

    /// `GET /sante/inaptitudes/avis` : file du médecin (avis demandés, pas encore donnés).
    pub async fn sante_inaptitudes_avis(&self) -> Result<Vec<InaptitudeEps>, ApiError> {
        self.appel(Methode::Get, "/sante/inaptitudes/avis", None)
            .await
    }

    /// `GET /sante/eleves/{id}/inaptitudes` : cercle (tout), professeur d'EPS de l'élève (ce qui s'applique),
    /// direction (nature et dates). Chaque lecture est tracée par le serveur.
    pub async fn sante_inaptitudes_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<InaptitudeEps>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/sante/eleves/{eleve}/inaptitudes"),
            None,
        )
        .await
    }

    /// `POST /sante/inaptitudes` : enregistre une inaptitude d'après un certificat (cercle de soins).
    pub async fn sante_inaptitude_enregistrer(
        &self,
        saisie: &SaisieInaptitude,
    ) -> Result<ResultatInaptitudeEps, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/sante/inaptitudes", Some(corps))
            .await
    }

    /// `POST /sante/inaptitudes/{id}/levee` : lève l'inaptitude (datée, une fois).
    pub async fn sante_inaptitude_lever(&self, id: Uuid) -> Result<InaptitudeEps, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/inaptitudes/{id}/levee"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /sante/inaptitudes/{id}/avis` : le médecin donne son avis (accusé, donné une fois).
    pub async fn sante_inaptitude_avis_donner(&self, id: Uuid) -> Result<InaptitudeEps, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/inaptitudes/{id}/avis"),
            Some(json!({})),
        )
        .await
    }
}
