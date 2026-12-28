//! Allocation de PFMP en mode suivi (socle 39, lot ST6) : routes d'`ent-api/src/stages_allocation.rs`.

use ent_types::stages_allocation::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    async fn allocation_envoyer<T: serde::Serialize>(
        &self,
        chemin: &str,
        b: Option<&T>,
    ) -> Result<(), ApiError> {
        let b = b
            .map(serde_json::to_value)
            .transpose()
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self.appel(Methode::Post, chemin, b).await?;
        Ok(())
    }

    pub async fn allocation_baremes(&self) -> Result<Vec<BaremeAllocationDto>, ApiError> {
        self.appel(Methode::Get, "/stages/allocation/baremes", None)
            .await
    }

    pub async fn allocation_ajouter_bareme(&self, b: &NouveauBaremeBody) -> Result<(), ApiError> {
        self.allocation_envoyer("/stages/allocation/baremes", Some(b))
            .await
    }

    pub async fn allocation_tableau(
        &self,
        annee: Option<i32>,
    ) -> Result<TableauAllocationDto, ApiError> {
        let q = annee.map(|a| format!("?annee={a}")).unwrap_or_default();
        self.appel(Methode::Get, &format!("/stages/allocation{q}"), None)
            .await
    }

    pub async fn allocation_exporter(&self, annee: i32) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!("/stages/allocation/export?annee={annee}"))
            .await
    }

    pub async fn allocation_preparer(&self, b: &AttributionBody) -> Result<Uuid, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            "/stages/allocation/attributions",
            Some(corps),
        )
        .await
    }

    pub async fn allocation_dossier(&self, id: Uuid) -> Result<DossierAllocationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/allocation/attributions/{id}"),
            None,
        )
        .await
    }

    pub async fn allocation_valider(&self, id: Uuid) -> Result<(), ApiError> {
        self.allocation_envoyer::<()>(
            &format!("/stages/allocation/attributions/{id}/validation"),
            None,
        )
        .await
    }

    pub async fn allocation_retirer(
        &self,
        id: Uuid,
        b: &MotifAllocationBody,
    ) -> Result<(), ApiError> {
        self.allocation_envoyer(
            &format!("/stages/allocation/attributions/{id}/retrait"),
            Some(b),
        )
        .await
    }

    pub async fn allocation_autorisation(
        &self,
        id: Uuid,
        b: &AutorisationAllocationBody,
    ) -> Result<(), ApiError> {
        self.allocation_envoyer(
            &format!("/stages/allocation/attributions/{id}/autorisation"),
            Some(b),
        )
        .await
    }

    pub async fn allocation_titulaire(
        &self,
        id: Uuid,
        b: &TitulaireAllocationBody,
    ) -> Result<(), ApiError> {
        self.allocation_envoyer(
            &format!("/stages/allocation/attributions/{id}/titulaire"),
            Some(b),
        )
        .await
    }

    pub async fn allocation_piece(
        &self,
        id: Uuid,
        b: &PieceAllocationBody,
    ) -> Result<(), ApiError> {
        self.allocation_envoyer(
            &format!("/stages/allocation/attributions/{id}/pieces"),
            Some(b),
        )
        .await
    }

    pub async fn allocation_retirer_piece(&self, id: Uuid, piece: Uuid) -> Result<(), ApiError> {
        self.allocation_envoyer::<()>(
            &format!("/stages/allocation/attributions/{id}/pieces/{piece}/retrait"),
            None,
        )
        .await
    }

    pub async fn allocation_calculer(
        &self,
        stage: Uuid,
        b: &CalculAllocationBody,
    ) -> Result<(), ApiError> {
        self.allocation_envoyer(
            &format!("/stages/allocation/periodes/{stage}/calcul"),
            Some(b),
        )
        .await
    }

    pub async fn allocation_controler(&self, stage: Uuid) -> Result<(), ApiError> {
        self.allocation_envoyer::<()>(
            &format!("/stages/allocation/periodes/{stage}/controle"),
            None,
        )
        .await
    }

    pub async fn allocation_reporter(
        &self,
        stage: Uuid,
        b: &ReportAllocationBody,
    ) -> Result<(), ApiError> {
        self.allocation_envoyer(
            &format!("/stages/allocation/periodes/{stage}/report"),
            Some(b),
        )
        .await
    }

    pub async fn allocation_versement(
        &self,
        stage: Uuid,
        b: &VersementAllocationBody,
    ) -> Result<(), ApiError> {
        self.allocation_envoyer(
            &format!("/stages/allocation/periodes/{stage}/versement"),
            Some(b),
        )
        .await
    }

    pub async fn allocation_comparer(
        &self,
        stage: Uuid,
        b: &ComparaisonAllocationBody,
    ) -> Result<(), ApiError> {
        self.allocation_envoyer(
            &format!("/stages/allocation/periodes/{stage}/comparaison"),
            Some(b),
        )
        .await
    }

    pub async fn mes_allocations(&self) -> Result<MesAllocationsDto, ApiError> {
        self.appel(Methode::Get, "/stages/mes-allocations", None)
            .await
    }

    pub async fn mon_allocation_autoriser(&self, id: Uuid) -> Result<(), ApiError> {
        self.allocation_envoyer::<()>(&format!("/stages/mes-allocations/{id}/autorisation"), None)
            .await
    }
}
