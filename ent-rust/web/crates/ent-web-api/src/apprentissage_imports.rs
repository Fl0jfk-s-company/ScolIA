//! Imports de fichiers du CFA (socle 51, lot PBA8) : `/apprentissage/echanges-cfa/{id}/imports`, `/apprentissage/imports/*`.
//! Le serveur juge le droit `interop.cfa` et toutes les règles ; ce client ne fait que transporter. Un import est une
//! **proposition** : une ligne ne crée jamais de contrat seule, un écart n'est jamais appliqué.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une ligne du fichier du CFA, telle qu'envoyée au serveur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LigneImportEnvoi {
    pub reference: String,
    pub siret: Option<String>,
    pub diplome_code: Option<String>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub mois: Option<NaiveDate>,
    pub jours_absents_cfa: Option<i32>,
}

/// Une ligne reçue et son état de traitement.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneImportApi {
    pub id: Uuid,
    pub reference: String,
    pub siret: Option<String>,
    pub diplome_code: Option<String>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub mois: Option<NaiveDate>,
    pub jours_absents_cfa: Option<i32>,
    pub statut: String,
    pub contrat_id: Option<Uuid>,
}

/// Un écart entre le fichier du CFA et ScolIA (jamais appliqué automatiquement).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EcartImportApi {
    pub ligne_id: Uuid,
    pub reference: String,
    pub contrat_id: Option<Uuid>,
    pub nature: String,
    pub valeur_cfa: String,
    pub valeur_scolia: String,
}

impl ApiClient {
    pub async fn apprentissage_recevoir_import(
        &self,
        echange: Uuid,
        nature: &str,
        lignes: &[LigneImportEnvoi],
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/echanges-cfa/{echange}/imports"),
            Some(serde_json::json!({ "nature": nature, "lignes": lignes })),
        )
        .await
    }

    pub async fn apprentissage_import_lignes(
        &self,
        import: Uuid,
    ) -> Result<Vec<LigneImportApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/imports/{import}/lignes"),
            None,
        )
        .await
    }

    pub async fn apprentissage_import_ecarts(
        &self,
        import: Uuid,
    ) -> Result<Vec<EcartImportApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/imports/{import}/ecarts"),
            None,
        )
        .await
    }

    /// Valide une ligne de contrat : la personne choisit l'élève et l'employeur ; rend l'identifiant du contrat créé.
    pub async fn apprentissage_valider_ligne(
        &self,
        ligne: Uuid,
        eleve: Uuid,
        employeur: Uuid,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/imports/lignes/{ligne}/valider"),
            Some(serde_json::json!({ "eleve_id": eleve, "employeur_entreprise_id": employeur })),
        )
        .await
    }

    pub async fn apprentissage_rejeter_ligne(&self, ligne: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/imports/lignes/{ligne}/rejeter"),
            None,
        )
        .await
    }
}
