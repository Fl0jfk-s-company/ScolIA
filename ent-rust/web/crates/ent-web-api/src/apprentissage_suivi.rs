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

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ContratSuiviApi {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub diplome_code: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub etat: String,
}

impl ApiClient {
    pub async fn apprentissage_contrats(&self) -> Result<Vec<ContratSuiviApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/contrats", None)
            .await
    }

    pub async fn apprentissage_planifier_visite(
        &self,
        contrat: Uuid,
        prevue_le: DateTime<Utc>,
        lieu: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "prevue_le": prevue_le, "lieu": if lieu.trim().is_empty() { None } else { Some(lieu.trim()) } });
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/visites"),
            Some(corps),
        )
        .await
    }

    pub async fn apprentissage_saisir_livret(
        &self,
        contrat: Uuid,
        code: &str,
        libelle: &str,
        observe_le: NaiveDate,
        appreciation: &str,
        niveau: Option<i16>,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "element_code": code, "element_libelle": libelle, "observe_le": observe_le, "appreciation": appreciation, "niveau": niveau });
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/livret"),
            Some(corps),
        )
        .await
    }

    pub async fn apprentissage_creer_entretien(
        &self,
        contrat: Uuid,
        tenu_le: NaiveDate,
        compte_rendu: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "tenu_le": tenu_le, "compte_rendu": compte_rendu });
        self.appel(
            Methode::Post,
            &format!("/apprentissage/contrats/{contrat}/entretiens"),
            Some(corps),
        )
        .await
    }

    pub async fn apprentissage_signaler(
        &self,
        contrat: Uuid,
        nature: &str,
        description: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "contrat_id": contrat, "nature": nature, "description": description });
        self.appel(Methode::Post, "/apprentissage/alertes", Some(corps))
            .await
    }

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
