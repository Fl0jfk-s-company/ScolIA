//! Demandes de changement d'enseignement ou de classe, correction d'une erreur de groupe et élèves ajoutés ou retirés
//! d'un cours (socle 5).

use chrono::NaiveDate;
use ent_types::structure_demandes::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Serialize)]
pub struct CorrectionGroupeSaisie {
    pub eleve_id: Uuid,
    pub groupe_errone: Uuid,
    pub groupe_juste: Option<Uuid>,
    pub apercu: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CorrectionGroupeResultat {
    pub applique: bool,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct MembreCoursDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    /// `inclusion` ou `exclusion`.
    pub nature: String,
    pub motif_code: String,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    pub annulee: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MembreCoursSaisie {
    pub eleve_id: Uuid,
    pub nature: String,
    pub motif_code: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

fn corps<T: Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    async fn envoi_sans_retour(
        &self,
        methode: Methode,
        chemin: &str,
        corps: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(methode, chemin, corps).await?;
        Ok(())
    }

    /// `GET /structure/demandes` (un élève pour la famille ; toutes pour la direction et le professeur principal).
    pub async fn demandes_structure(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DemandeStructureDto>, ApiError> {
        let q = eleve.map(|e| format!("?eleve_id={e}")).unwrap_or_default();
        self.appel(Methode::Get, &format!("/structure/demandes{q}"), None)
            .await
    }

    pub async fn demande_structure_contexte(
        &self,
        eleve: Uuid,
    ) -> Result<DemandeStructureContexteDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/demandes/contexte?eleve_id={eleve}"),
            None,
        )
        .await
    }

    pub async fn demande_structure_deposer(
        &self,
        s: &DemandeStructureSaisie,
    ) -> Result<(), ApiError> {
        self.envoi_sans_retour(Methode::Post, "/structure/demandes", Some(corps(s)?))
            .await
    }

    pub async fn demande_structure_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.envoi_sans_retour(
            Methode::Post,
            &format!("/structure/demandes/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn demande_structure_avis(
        &self,
        id: Uuid,
        s: &DemandeStructureAvisSaisie,
    ) -> Result<(), ApiError> {
        self.envoi_sans_retour(
            Methode::Post,
            &format!("/structure/demandes/{id}/avis"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn demande_structure_decider(
        &self,
        id: Uuid,
        s: &DemandeStructureDecisionSaisie,
    ) -> Result<DemandeStructureDecisionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/demandes/{id}/decision"),
            Some(corps(s)?),
        )
        .await
    }

    /// `POST /structure/affectations/correction` : aperçu (rien n'est écrit) ou correction à la date d'origine.
    pub async fn corriger_groupe(
        &self,
        s: &CorrectionGroupeSaisie,
    ) -> Result<CorrectionGroupeResultat, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/affectations/correction",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn membres_cours(&self, cours: Uuid) -> Result<Vec<MembreCoursDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/referentiel/cours/{cours}/membres"),
            None,
        )
        .await
    }

    pub async fn membre_cours_ajouter(
        &self,
        cours: Uuid,
        s: &MembreCoursSaisie,
    ) -> Result<MembreCoursDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/referentiel/cours/{cours}/membres"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn membre_cours_annuler(&self, membre: Uuid) -> Result<(), ApiError> {
        self.envoi_sans_retour(
            Methode::Post,
            &format!("/referentiel/cours-membres/{membre}/annuler"),
            None,
        )
        .await
    }
}
