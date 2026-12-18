//! Consignes de santé (socle 34, lot S2c, écrans SW5) : routes `/sante/consignes…` et
//! `/sante/eleves/{id}/consignes` d'`ent-api`, inchangées. Une consigne dit à l'adulte **quoi faire**, jamais
//! pourquoi : catalogue fermé de libellés, aucun nom de maladie. Qui lit quelle audience, les élèves à fiche
//! protégée (comptés, jamais listés) et le cercle de soins sont décidés par le serveur. Les types du serveur
//! vivent dans `ent-db` : on en lit ici la forme JSON.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Entrée du catalogue fermé : le libellé est le seul texte publié.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EntreeConsigne {
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub audiences: Vec<String>,
}

/// Une consigne en vigueur. `source` et `motif_manuelle` : cercle de soins seulement.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ConsigneSante {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub audiences: Vec<String>,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub motif_manuelle: Option<String>,
    #[serde(default)]
    pub retire_le: Option<chrono::DateTime<chrono::Utc>>,
}

/// Trousse telle qu'un adulte de l'audience la voit : lieu et état (sans mot médical).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TrousseConsigne {
    pub id: Uuid,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    pub lieu: String,
    #[serde(default)]
    pub portee_par_eleve: bool,
    #[serde(default)]
    pub conservation: String,
    pub etat: String,
    #[serde(default)]
    pub peremption: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneConsignesDuJour {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub consignes: Vec<ConsigneSante>,
    #[serde(default)]
    pub trousses: Vec<TrousseConsigne>,
}

/// Liste du jour d'une audience. `masques` : élèves à fiche protégée, comptés seulement.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ConsignesDuJour {
    pub audience: String,
    pub jour: NaiveDate,
    #[serde(default)]
    pub eleves: Vec<LigneConsignesDuJour>,
    #[serde(default)]
    pub masques: usize,
}

/// Consignes d'un élève (`cercle` : le lecteur voit l'historique et les sources).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ConsignesEleveSante {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub cercle: bool,
    #[serde(default)]
    pub consignes: Vec<ConsigneSante>,
    #[serde(default)]
    pub trousses: Vec<TrousseConsigne>,
}

/// Corps de `POST /sante/consignes` pour une consigne **sans PAI** (motif codé, trois mois au plus). Les
/// consignes d'un PAI se publient par sa version signée (écrans du PAI).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SaisieConsigne {
    pub eleve_id: Uuid,
    pub code: String,
    pub audiences: Vec<String>,
    pub source: String,
    pub source_ref: Option<Uuid>,
    pub motif_manuelle: Option<String>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
}

impl ApiClient {
    /// `GET /sante/consignes/catalogue` : codes, libellés et audiences permises (aucune donnée d'élève).
    pub async fn sante_consignes_catalogue(&self) -> Result<Vec<EntreeConsigne>, ApiError> {
        self.appel(Methode::Get, "/sante/consignes/catalogue", None)
            .await
    }

    /// `GET /sante/consignes/du-jour?audience=` : `restauration`, `professeurs`, `sorties`, `internat_nuit` ou
    /// `aesh` (ses élèves du jour). Chaque lecture est tracée par le serveur.
    pub async fn sante_consignes_du_jour(
        &self,
        audience: &str,
    ) -> Result<ConsignesDuJour, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/sante/consignes/du-jour?audience={audience}"),
            None,
        )
        .await
    }

    /// `GET /sante/eleves/{id}/consignes` : consignes et trousses d'un élève selon le lecteur.
    pub async fn sante_consignes_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<ConsignesEleveSante, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/sante/eleves/{eleve}/consignes"),
            None,
        )
        .await
    }

    /// `POST /sante/consignes` : publie une consigne (cercle de soins).
    pub async fn sante_consigne_publier(
        &self,
        saisie: &SaisieConsigne,
    ) -> Result<ConsigneSante, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/sante/consignes", Some(corps))
            .await
    }

    /// `POST /sante/consignes/{id}/retrait` : retrait daté, une fois ; l'historique reste au cercle.
    pub async fn sante_consigne_retirer(&self, id: Uuid) -> Result<ConsigneSante, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/consignes/{id}/retrait"),
            Some(serde_json::json!({})),
        )
        .await
    }
}
