//! Pilotage et conformité du socle 44 (RM10, RM12) : routes `/materiel/pilotage/*` d'`ent-api`. Droits : le serveur.

use ent_types::materiel_pilotage::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn materiel_pilotage_indicateurs(&self) -> Result<IndicateursDto, ApiError> {
        self.appel(Methode::Get, "/materiel/pilotage/indicateurs", None)
            .await
    }

    pub async fn pilotage_cfc(&self) -> Result<CfcTableauDto, ApiError> {
        self.appel(Methode::Get, "/materiel/pilotage/cfc", None)
            .await
    }

    pub async fn pilotage_cfc_reglage(&self, s: &CfcReglageDto) -> Result<CfcReglageDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/pilotage/cfc/reglage",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn pilotage_cfc_periode_creer(
        &self,
        s: &CfcPeriodeSaisieDto,
    ) -> Result<CfcPeriodeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/pilotage/cfc/periodes",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn pilotage_cfc_export(&self, periode: Uuid) -> Result<CfcExportDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/materiel/pilotage/cfc/periodes/{periode}/export"),
            None,
        )
        .await
    }

    pub async fn pilotage_cfc_mes_oeuvres(&self) -> Result<CfcMesOeuvresDto, ApiError> {
        self.appel(Methode::Get, "/materiel/pilotage/cfc/mes-oeuvres", None)
            .await
    }

    pub async fn pilotage_cfc_ligne_ajouter(
        &self,
        s: &CfcLigneSaisieDto,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/pilotage/cfc/lignes",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn pilotage_cfc_ligne_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/pilotage/cfc/lignes/{id}/retirer"),
            Some(json!({})),
        )
        .await
    }

    pub async fn pilotage_mes_donnees(&self) -> Result<DonneesPersonneDto, ApiError> {
        self.appel(Methode::Get, "/materiel/pilotage/donnees", None)
            .await
    }

    pub async fn pilotage_purge_apercu(&self) -> Result<PurgeDto, ApiError> {
        self.appel(Methode::Get, "/materiel/pilotage/purge", None)
            .await
    }

    pub async fn pilotage_purger(&self, total_attendu: i64) -> Result<PurgeDto, ApiError> {
        let c = corps(&PurgeConfirmationDto { total_attendu })?;
        self.appel(Methode::Post, "/materiel/pilotage/purge", Some(c))
            .await
    }

    pub async fn pilotage_conservation(&self) -> Result<ConservationEtatDto, ApiError> {
        self.appel(Methode::Get, "/materiel/pilotage/conservation", None)
            .await
    }

    pub async fn pilotage_conservation_regler(
        &self,
        s: &ConservationDto,
    ) -> Result<ConservationEtatDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/pilotage/conservation",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn pilotage_consultations(&self) -> Result<Vec<ConsultationDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/pilotage/consultations", None)
            .await
    }
}
