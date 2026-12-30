//! Socle 17, compléments côté web : informations du jour, budget d'attention, apparitions sur les images,
//! personnels sans compte, cibles de personnels, affiche.

use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct InformationsDuJourDto {
    #[serde(default)]
    pub menus: Vec<String>,
    #[serde(default)]
    pub cours_annules: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AuteurBudgetDto {
    #[serde(default)]
    pub auteur: Option<String>,
    pub nb_publications: i64,
    pub nb_avis: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct NiveauBudgetDto {
    pub niveau: String,
    pub nb_familles: i64,
    pub avis_moyens_7j: f64,
    pub nb_au_dela: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TableauBudgetDto {
    pub seuil: i64,
    pub auteurs: Vec<AuteurBudgetDto>,
    pub niveaux: Vec<NiveauBudgetDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApparitionDto {
    pub publication_id: Uuid,
    pub image_id: Uuid,
    pub titre: String,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub prenom: Option<String>,
    pub texte_alternatif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CiblePersonnelsDto {
    /// `mission` | `equipe`.
    #[serde(rename = "type_")]
    pub type_: String,
    pub id: Uuid,
    pub libelle: String,
}

pub fn adresse_affiche_publication(id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/publications/{id}/affiche.pdf")
}

impl ApiClient {
    pub async fn informations_du_jour(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<InformationsDuJourDto, ApiError> {
        let chemin = match eleve {
            Some(e) => format!("/publications/jour?eleve_id={e}"),
            None => "/publications/jour".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn tableau_budget_publications(&self) -> Result<TableauBudgetDto, ApiError> {
        self.appel(Methode::Get, "/publications/budget", None).await
    }

    pub async fn apparitions_images(&self) -> Result<Vec<ApparitionDto>, ApiError> {
        self.appel(Methode::Get, "/publications/apparitions", None)
            .await
    }

    pub async fn personnels_sans_compte(&self) -> Result<Vec<String>, ApiError> {
        self.appel(Methode::Get, "/publications/personnels-sans-compte", None)
            .await
    }

    pub async fn cibles_personnels(&self) -> Result<Vec<CiblePersonnelsDto>, ApiError> {
        self.appel(Methode::Get, "/publications/cibles-personnels", None)
            .await
    }
}
