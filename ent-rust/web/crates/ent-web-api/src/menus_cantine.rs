//! Menus de la cantine (socle 40, lot R5). La cuisine tient le catalogue des plats et leurs allergènes,
//! compose puis publie le menu de chaque service (`/repas/plats`, `/repas/menus`) ; les familles et les élèves
//! lisent le menu du jour (`GET /menus-cantine`), où la publication du midi est reportée.

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlatCantine {
    pub id: Uuid,
    pub libelle: String,
    pub categorie: String,
    pub vegetarien: bool,
    #[serde(default)]
    pub origine_viande: Option<String>,
    pub de_saison: bool,
    pub actif: bool,
    /// Les 14 allergènes : `(code, présence)`.
    pub allergenes: Vec<(String, String)>,
    pub labels: Vec<String>,
    /// Allergènes non renseignés : le plat ne peut pas être publié.
    pub manquants: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct LignePlatMenu {
    #[serde(default)]
    pub option: Option<String>,
    pub plat_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct JourMenuCuisine {
    pub menu_id: Uuid,
    pub jour: NaiveDate,
    #[serde(default)]
    pub version_publiee: Option<i16>,
    pub publiees: Vec<LignePlatMenu>,
    #[serde(default)]
    pub brouillon: Option<Vec<LignePlatMenu>>,
}

/// Réponse d'une publication : publiée (avec des avertissements) ou bloquée par des allergènes manquants.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub enum PublicationMenuCantine {
    Publie {
        version: i16,
        avertissements: Vec<String>,
    },
    Bloque {
        vide: bool,
        plats: Vec<(String, Vec<String>)>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MenuDuJour {
    pub jour: NaiveDate,
    pub entree: String,
    pub plat: String,
    pub dessert: String,
    #[serde(default)]
    pub notes: String,
}

impl ApiClient {
    /// `GET /repas/plats`.
    pub async fn plats_cantine(&self) -> Result<Vec<PlatCantine>, ApiError> {
        self.appel(Methode::Get, "/repas/plats", None).await
    }

    /// `POST /repas/plats` : un plat neuf a ses 14 allergènes « non renseigné ».
    pub async fn plat_cantine_creer(
        &self,
        libelle: &str,
        categorie: &str,
        vegetarien: bool,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "libelle": libelle, "categorie": categorie, "vegetarien": vegetarien,
        });
        self.appel(Methode::Post, "/repas/plats", Some(corps)).await
    }

    /// `PUT /repas/plats/{id}` : retirer ou remettre un plat du catalogue.
    pub async fn plat_cantine_modifier(
        &self,
        plat: &PlatCantine,
        actif: bool,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({
            "libelle": plat.libelle, "categorie": plat.categorie, "vegetarien": plat.vegetarien,
            "origine_viande": plat.origine_viande, "de_saison": plat.de_saison, "actif": actif,
        });
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                &format!("/repas/plats/{}", plat.id),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    /// `PUT /repas/plats/{id}/allergenes`.
    pub async fn plat_cantine_allergenes(
        &self,
        plat_id: Uuid,
        presences: Vec<(String, String)>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "presences": presences });
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                &format!("/repas/plats/{plat_id}/allergenes"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    /// `GET /repas/menus?activite_id=&lundi=`.
    pub async fn menus_cuisine(
        &self,
        activite_id: Uuid,
        lundi: NaiveDate,
    ) -> Result<Vec<JourMenuCuisine>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/repas/menus?activite_id={activite_id}&lundi={lundi}"),
            None,
        )
        .await
    }

    /// `PUT /repas/menus` : pose le brouillon d'un jour et renvoie l'identifiant du menu.
    pub async fn menu_brouillon(
        &self,
        activite_id: Uuid,
        jour: NaiveDate,
        lignes: &[LignePlatMenu],
    ) -> Result<Uuid, ApiError> {
        let corps =
            serde_json::json!({ "activite_id": activite_id, "jour": jour, "lignes": lignes });
        self.appel(Methode::Put, "/repas/menus", Some(corps)).await
    }

    /// `POST /repas/menus/{id}/publication`.
    pub async fn menu_publier(
        &self,
        menu_id: Uuid,
        motif: Option<&str>,
    ) -> Result<PublicationMenuCantine, ApiError> {
        let corps = serde_json::json!({ "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/repas/menus/{menu_id}/publication"),
            Some(corps),
        )
        .await
    }

    /// `GET /menus-cantine?debut=&fin=` : les menus publiés (familles, élèves).
    pub async fn menus_du_jour(
        &self,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<MenuDuJour>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/menus-cantine?debut={debut}&fin={fin}"),
            None,
        )
        .await
    }
}
