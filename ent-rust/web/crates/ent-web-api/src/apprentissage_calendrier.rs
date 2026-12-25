//! Calendrier d'alternance et resynchronisation d'un contrat (socle 51, lots PBA6 et PBA8) : `/apprentissage/alternances/*`,
//! `/apprentissage/alternance/exceptions`, `/apprentissage/contrats/{id}/resynchroniser`.
//! Le serveur juge les droits (`apprentissage.calendrier`, `interop.cfa`) et toutes les règles ; ce client ne fait que transporter.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Un jour d'un calendrier d'alternance : `lieu` vaut `centre`, `entreprise` ou `conge`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JourAlternanceApi {
    pub jour: NaiveDate,
    pub lieu: String,
}

/// Une version de calendrier d'alternance et ses jours.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CalendrierAlternanceApi {
    pub id: Uuid,
    pub groupe_id: Uuid,
    pub annee_id: Uuid,
    pub libelle: String,
    pub version: i32,
    pub publie: bool,
    pub jours: Vec<JourAlternanceApi>,
}

impl ApiClient {
    /// Crée la première version (en préparation) du calendrier d'un groupe pour une année.
    pub async fn apprentissage_creer_calendrier(
        &self,
        groupe: Uuid,
        annee: Uuid,
        libelle: &str,
        jours: &[JourAlternanceApi],
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/apprentissage/alternances",
            Some(serde_json::json!({
                "groupe_id": groupe, "annee_id": annee, "libelle": libelle, "jours": jours,
            })),
        )
        .await
    }

    pub async fn apprentissage_lire_calendrier(
        &self,
        calendrier: Uuid,
    ) -> Result<CalendrierAlternanceApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/alternances/{calendrier}"),
            None,
        )
        .await
    }

    /// Complète ou corrige les jours d'une version en préparation (une version publiée est figée).
    pub async fn apprentissage_ecrire_jours(
        &self,
        calendrier: Uuid,
        jours: &[JourAlternanceApi],
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/alternances/{calendrier}/jours"),
            Some(serde_json::json!({ "jours": jours })),
        )
        .await
    }

    /// Ouvre la version suivante, en préparation, d'un calendrier publié.
    pub async fn apprentissage_nouvelle_version_calendrier(
        &self,
        calendrier: Uuid,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/alternances/{calendrier}/versions"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// Exception individuelle : un jour, un lieu, un motif obligatoire.
    pub async fn apprentissage_exception_calendrier(
        &self,
        eleve: Uuid,
        jour: NaiveDate,
        lieu: &str,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/apprentissage/alternance/exceptions",
            Some(serde_json::json!({ "eleve_id": eleve, "jour": jour, "lieu": lieu, "motif": motif })),
        )
        .await
    }

    /// Resynchronise un contrat sur un import du CFA ; rend le nombre de faits consignés.
    pub async fn apprentissage_resynchroniser_contrat(
        &self,
        contrat: Uuid,
        import: Uuid,
        date_effet: Option<NaiveDate>,
    ) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/resynchroniser"),
            Some(serde_json::json!({ "import_id": import, "date_effet": date_effet })),
        )
        .await
    }
}
