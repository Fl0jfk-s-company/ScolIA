//! Visites de suivi des stages (socle 39, lot ST4) : appels de `/stages/visites` et `/stages/dossiers/{id}/visites`.

use ent_types::stages_visites::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    async fn visite_envoyer<T: serde::Serialize>(
        &self,
        chemin: &str,
        b: &T,
    ) -> Result<(), ApiError> {
        let b = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self.appel(Methode::Post, chemin, Some(b)).await?;
        Ok(())
    }

    pub async fn stages_visites_a_faire(&self) -> Result<Vec<VisiteAFaireDto>, ApiError> {
        self.appel(Methode::Get, "/stages/visites", None).await
    }

    pub async fn stages_visites(&self, id: Uuid) -> Result<VisitesStageDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/dossiers/{id}/visites"),
            None,
        )
        .await
    }

    pub async fn stages_planifier_visite(
        &self,
        id: Uuid,
        b: &PlanifierVisiteStageBody,
    ) -> Result<(), ApiError> {
        self.visite_envoyer(&format!("/stages/dossiers/{id}/visites"), b)
            .await
    }

    pub async fn stages_compte_rendu_visite(
        &self,
        id: Uuid,
        visite: Uuid,
        b: &CompteRenduVisiteBody,
    ) -> Result<(), ApiError> {
        self.visite_envoyer(
            &format!("/stages/dossiers/{id}/visites/{visite}/compte-rendu"),
            b,
        )
        .await
    }

    pub async fn stages_remplacer_visite(
        &self,
        id: Uuid,
        visite: Uuid,
        b: &RemplacerVisiteStageBody,
    ) -> Result<(), ApiError> {
        self.visite_envoyer(
            &format!("/stages/dossiers/{id}/visites/{visite}/distance"),
            b,
        )
        .await
    }

    pub async fn stages_annuler_visite(
        &self,
        id: Uuid,
        visite: Uuid,
        b: &AnnulerVisiteStageBody,
    ) -> Result<(), ApiError> {
        self.visite_envoyer(
            &format!("/stages/dossiers/{id}/visites/{visite}/annulation"),
            b,
        )
        .await
    }

    pub async fn stages_evaluer_accueil(
        &self,
        id: Uuid,
        b: &AccueilStageDto,
    ) -> Result<(), ApiError> {
        self.visite_envoyer(&format!("/stages/dossiers/{id}/accueil"), b)
            .await
    }
}
