//! CDI (socle 45, lot BIB5) : récolement, désherbage proposé et import du catalogue.

use ent_types::cdi_stock::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn cdi_recolements(&self) -> Result<Vec<RecolementCdiDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/recolements", None).await
    }

    pub async fn cdi_ouvrir_recolement(
        &self,
        n: &NouveauRecolementCdi,
    ) -> Result<RecolementCdiDto, ApiError> {
        self.appel(Methode::Post, "/cdi/recolements", corps(n)?)
            .await
    }

    pub async fn cdi_scanner_recolement(
        &self,
        id: Uuid,
        s: &ScanRecolementCdi,
    ) -> Result<RecolementCdiDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/recolements/{id}/scans"),
            corps(s)?,
        )
        .await
    }

    pub async fn cdi_bilan_recolement(&self, id: Uuid) -> Result<BilanRecolementCdi, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/recolements/{id}/bilan"), None)
            .await
    }

    pub async fn cdi_clore_recolement(
        &self,
        id: Uuid,
        c: &CloreRecolementCdi,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/recolements/{id}/cloture"),
            corps(c)?,
        )
        .await
    }

    pub async fn cdi_desherbage(
        &self,
        annees: i32,
    ) -> Result<Vec<PropositionDesherbageCdi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/desherbage?annees={annees}"),
            None,
        )
        .await
    }

    pub async fn cdi_lots_import(&self) -> Result<Vec<LotImportCdiDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/imports", None).await
    }

    pub async fn cdi_annuler_lot_import(
        &self,
        lot: Uuid,
    ) -> Result<AnnulationImportCdiDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/imports/{lot}/annulation"),
            None,
        )
        .await
    }

    pub async fn cdi_importer(
        &self,
        i: &ImportCatalogueCdi,
    ) -> Result<ResultatImportCdi, ApiError> {
        self.appel(Methode::Post, "/cdi/import", corps(i)?).await
    }

    pub async fn cdi_importer_unimarc(
        &self,
        i: &ImportUnimarcCdi,
    ) -> Result<ResultatImportCdi, ApiError> {
        self.appel(Methode::Post, "/cdi/import-unimarc", corps(i)?)
            .await
    }
}
