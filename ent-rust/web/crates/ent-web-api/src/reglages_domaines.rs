//! Réglages de domaine qui n'avaient aucun écran : visioconférence, suivi social et vie
//! de l'internat. Le serveur contrôle les droits et les bornes.

use ent_types::internat_vie::{ReglagesVieDto, ReglagesVieSaisieDto};
use serde::{Deserialize, Serialize};

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReglagesVisioDto {
    pub enregistrement_cours_permis: bool,
    pub ouverture_anticipee_min: i16,
    pub fermeture_tolerance_min: i16,
    pub retard_seuil_min: i16,
    pub filigrane: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParametreSuiviDto {
    pub crip_libelle: Option<String>,
    pub crip_canal: Option<String>,
    pub crip_adresse: Option<String>,
    pub parquet_libelle: Option<String>,
    pub parquet_adresse: Option<String>,
    pub delai_prise_heures: i16,
    pub delai_reponse_demande_heures: i16,
    pub relance_ip_jours: i16,
}

fn corps<T: Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /visio/reglages`.
    pub async fn reglages_visio(&self) -> Result<ReglagesVisioDto, ApiError> {
        self.appel(Methode::Get, "/visio/reglages", None).await
    }

    /// `PUT /visio/reglages` (`visio.parametrer`).
    pub async fn definir_reglages_visio(&self, r: &ReglagesVisioDto) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/visio/reglages", corps(r)?).await
    }

    /// `GET /suivi/parametres` (`suivi.parametrer`).
    pub async fn parametres_suivi(&self) -> Result<ParametreSuiviDto, ApiError> {
        self.appel(Methode::Get, "/suivi/parametres", None).await
    }

    /// `PUT /suivi/parametres`.
    pub async fn definir_parametres_suivi(&self, p: &ParametreSuiviDto) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/suivi/parametres", corps(p)?)
            .await
    }

    /// `GET /internat/reglages-vie` (`internat.lire`).
    pub async fn reglages_vie_internat(&self) -> Result<ReglagesVieDto, ApiError> {
        self.appel(Methode::Get, "/internat/reglages-vie", None)
            .await
    }

    /// `PUT /internat/reglages-vie` (`internat.gerer`).
    pub async fn definir_reglages_vie_internat(
        &self,
        r: &ReglagesVieSaisieDto,
    ) -> Result<ReglagesVieDto, ApiError> {
        self.appel(Methode::Put, "/internat/reglages-vie", corps(r)?)
            .await
    }
}
