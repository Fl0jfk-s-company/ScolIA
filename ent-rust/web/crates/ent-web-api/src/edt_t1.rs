//! Construction des versions d'emploi du temps : routes `/edt/…` d'`ent-api` (lot T1).

use ent_types::edt_t1::{
    BesoinEdtDto, ConflitPlanDto, EchangePlacementBody, NouveauPlacementBody, NouvelleVersionBody,
    PlacementEdtDto, PositionPlacementDto, RapportRepriseDto, ReglerBesoinBody, VerrousBody,
    VersionEdtDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn json<T: serde::Serialize>(b: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn versions_edt(&self, annee: Uuid) -> Result<Vec<VersionEdtDto>, ApiError> {
        self.appel(Methode::Get, &format!("/edt/annees/{annee}/versions"), None)
            .await
    }

    pub async fn creer_version_edt(
        &self,
        annee: Uuid,
        b: &NouvelleVersionBody,
    ) -> Result<VersionEdtDto, ApiError> {
        let chemin = format!("/edt/annees/{annee}/versions");
        self.appel(Methode::Post, &chemin, Some(json(b)?)).await
    }

    /// Reprend l'emploi du temps importé de l'année dans une version rattachée aux cours.
    pub async fn reprendre_creneaux_edt(&self, annee: Uuid) -> Result<RapportRepriseDto, ApiError> {
        self.appel(Methode::Post, &format!("/edt/annees/{annee}/reprise"), None)
            .await
    }

    pub async fn abandonner_version_edt(&self, version: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Delete, &format!("/edt/versions/{version}"), None)
            .await
    }

    pub async fn placements_edt(&self, version: Uuid) -> Result<Vec<PlacementEdtDto>, ApiError> {
        let chemin = format!("/edt/versions/{version}/placements");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn conflits_version_edt(
        &self,
        version: Uuid,
    ) -> Result<Vec<ConflitPlanDto>, ApiError> {
        let chemin = format!("/edt/versions/{version}/conflits");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn placer_cours_edt(
        &self,
        version: Uuid,
        b: &NouveauPlacementBody,
    ) -> Result<PlacementEdtDto, ApiError> {
        let chemin = format!("/edt/versions/{version}/placements");
        self.appel(Methode::Post, &chemin, Some(json(b)?)).await
    }

    pub async fn deplacer_placement_edt(
        &self,
        placement: Uuid,
        b: &PositionPlacementDto,
    ) -> Result<PlacementEdtDto, ApiError> {
        let chemin = format!("/edt/placements/{placement}");
        self.appel(Methode::Put, &chemin, Some(json(b)?)).await
    }

    /// Déplace aussi les cours de la barrette posés sur la même case.
    pub async fn deplacer_barrette_edt(
        &self,
        placement: Uuid,
        b: &PositionPlacementDto,
    ) -> Result<PlacementEdtDto, ApiError> {
        let chemin = format!("/edt/placements/{placement}?barrette=true");
        self.appel(Methode::Put, &chemin, Some(json(b)?)).await
    }

    pub async fn besoins_edt(&self, version: Uuid) -> Result<Vec<BesoinEdtDto>, ApiError> {
        let chemin = format!("/edt/versions/{version}/besoins");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn regler_besoin_edt(
        &self,
        version: Uuid,
        cours: Uuid,
        b: &ReglerBesoinBody,
    ) -> Result<(), ApiError> {
        let chemin = format!("/edt/versions/{version}/besoins/{cours}");
        self.appel::<()>(Methode::Put, &chemin, Some(json(b)?))
            .await
    }

    pub async fn retirer_placement_edt(&self, placement: Uuid) -> Result<(), ApiError> {
        let chemin = format!("/edt/placements/{placement}");
        self.appel::<()>(Methode::Delete, &chemin, None).await
    }

    pub async fn verrouiller_placements_edt(
        &self,
        version: Uuid,
        b: &VerrousBody,
    ) -> Result<(), ApiError> {
        let chemin = format!("/edt/versions/{version}/verrous");
        self.appel::<()>(Methode::Post, &chemin, Some(json(b)?))
            .await
    }

    pub async fn echanger_placements_edt(&self, premier: Uuid, avec: Uuid) -> Result<(), ApiError> {
        let chemin = format!("/edt/placements/{premier}/echanger");
        let b = EchangePlacementBody { avec };
        self.appel::<()>(Methode::Post, &chemin, Some(json(&b)?))
            .await
    }
}
