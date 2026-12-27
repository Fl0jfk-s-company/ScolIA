//! Préparation de l'année suivante (socle 6, lot P8, PRS-51, PRS-127 à PRS-132). Types d'`ent-types`.

use ent_types::personnels_prevision::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn mes_voeux(&self) -> Result<MesVoeuxDto, ApiError> {
        self.appel(Methode::Get, "/mes-voeux", None).await
    }

    pub async fn deposer_voeux(
        &self,
        annee: Uuid,
        b: &DeposerVoeuxBody,
    ) -> Result<VoeuDto, ApiError> {
        self.appel(Methode::Put, &format!("/mes-voeux/{annee}"), Some(json!(b)))
            .await
    }

    pub async fn voeux(&self, annee: Uuid) -> Result<VoeuxDto, ApiError> {
        self.appel(Methode::Get, &format!("/personnels/voeux/{annee}"), None)
            .await
    }

    pub async fn voeux_campagne(
        &self,
        annee: Uuid,
        b: &OuvrirCampagneBody,
    ) -> Result<CampagneVoeuxDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/personnels/voeux/{annee}/campagne"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn scenarios(&self, annee: Uuid) -> Result<ScenariosDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/scenarios/{annee}"),
            None,
        )
        .await
    }

    pub async fn scenario_creer(
        &self,
        annee: Uuid,
        b: &CreerScenarioBody,
    ) -> Result<ScenarioCreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/scenarios/{annee}"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn scenario(&self, id: Uuid) -> Result<ScenarioDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/scenarios/detail/{id}"),
            None,
        )
        .await
    }

    pub async fn scenario_modifier(
        &self,
        id: Uuid,
        b: &ModifierScenarioBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/personnels/scenarios/detail/{id}"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn scenario_supprimer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/personnels/scenarios/detail/{id}"),
            None,
        )
        .await
    }

    pub async fn scenario_proposer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/scenarios/detail/{id}/proposition"),
            None,
        )
        .await
    }

    pub async fn scenario_arbitrer(
        &self,
        id: Uuid,
        b: &ArbitrerScenarioBody,
    ) -> Result<ArbitrageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/scenarios/detail/{id}/arbitrage"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn prevision(&self, annee: Uuid) -> Result<PublicationPrevisionDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/prevision/{annee}"),
            None,
        )
        .await
    }

    /// Publie, ou republie : chacun est prévenu.
    pub async fn prevision_publier(
        &self,
        annee: Uuid,
    ) -> Result<PublicationPrevisionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/prevision/{annee}"),
            None,
        )
        .await
    }

    pub async fn ma_prevision(&self) -> Result<Vec<MaPrevisionDto>, ApiError> {
        self.appel(Methode::Get, "/ma-prevision", None).await
    }

    pub async fn services_dus(&self, annee: Uuid) -> Result<ServicesDusDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/service-du/{annee}"),
            None,
        )
        .await
    }

    pub async fn service_du_modifier(
        &self,
        annee: Uuid,
        agent: Uuid,
        b: &ServiceDuBody,
    ) -> Result<ServiceDuDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/personnels/service-du/{annee}/{agent}"),
            Some(json!(b)),
        )
        .await
    }

    /// Fige le service et l'envoie à signer.
    pub async fn etat_service_preparer(
        &self,
        annee: Uuid,
        agent: Uuid,
    ) -> Result<EtatServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/service-du/{annee}/{agent}/etat"),
            None,
        )
        .await
    }

    pub async fn mon_service(&self) -> Result<Vec<MonServiceDto>, ApiError> {
        self.appel(Methode::Get, "/mon-service", None).await
    }

    pub async fn etat_service_reserves(&self, id: Uuid, b: &ReservesBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/mon-service/etats/{id}/reserves"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn etat_service_defi(&self, id: Uuid) -> Result<DefiEtatServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/mon-service/etats/{id}/signature/defi"),
            None,
        )
        .await
    }

    pub async fn etat_service_signer(
        &self,
        id: Uuid,
        defi_id: Uuid,
        credential: Value,
    ) -> Result<(), ApiError> {
        let b = SignerEtatServiceBody {
            defi_id,
            credential,
        };
        self.appel(
            Methode::Post,
            &format!("/mon-service/etats/{id}/signature"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn missions_remunerees(
        &self,
        annee: Uuid,
    ) -> Result<Vec<MissionRemunereeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/missions-remunerees/{annee}"),
            None,
        )
        .await
    }

    pub async fn mission_remuneration(
        &self,
        id: Uuid,
        b: &RemunerationMissionBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/personnels/missions/{id}/remuneration"),
            Some(json!(b)),
        )
        .await
    }
}
