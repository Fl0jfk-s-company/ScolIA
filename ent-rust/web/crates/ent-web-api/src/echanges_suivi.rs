//! Socle 9, suite : tableau de bord des échanges, comparaison de lots, disparus, exports datés et abonnements.

use ent_types::echanges_suivi::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

/// Lien de téléchargement des effectifs à une date (`AAAA-MM-JJ`, déjà contrôlée par l'écran).
pub fn lien_export_effectifs(date: &str) -> String {
    format!("{PREFIXE_RELAIS}/exports/effectifs.csv?date={date}")
}

pub fn lien_export_registre_eleves() -> String {
    format!("{PREFIXE_RELAIS}/exports/registre-eleves.csv")
}

impl ApiClient {
    pub async fn echanges_tableau(&self) -> Result<TableauEchangesDto, ApiError> {
        self.appel(Methode::Get, "/imports/tableau", None).await
    }

    pub async fn imports_decider_bloc(
        &self,
        lot: Uuid,
        b: &DeciderBlocBody,
    ) -> Result<BlocDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/imports/{lot}/ecarts/bloc"),
            Some(serde_json::json!(b)),
        )
        .await
    }

    pub async fn imports_comparer(
        &self,
        lot: Uuid,
        autre: Uuid,
    ) -> Result<ComparaisonLotsDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/imports/{lot}/comparer/{autre}"),
            None,
        )
        .await
    }

    pub async fn imports_disparus(&self, lot: Uuid) -> Result<Vec<DisparuDto>, ApiError> {
        self.appel(Methode::Get, &format!("/imports/{lot}/disparus"), None)
            .await
    }

    pub async fn imports_decider_disparu(
        &self,
        lot: Uuid,
        b: &DeciderDisparuBody,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/imports/{lot}/disparus"),
            Some(serde_json::json!(b)),
        )
        .await
        .map(|_| ())
    }

    /// Le dossier de transfert d'un élève (JSON à enregistrer).
    pub async fn exporter_transfert(
        &self,
        eleve: Uuid,
        destination: &str,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/exports/transfert/{eleve}"),
            Some(serde_json::json!({ "destination": destination })),
        )
        .await
    }

    pub async fn abonnes_calendriers(&self) -> Result<Vec<AbonnesDto>, ApiError> {
        self.appel(Methode::Get, "/calendriers/abonnes", None).await
    }

    pub async fn revoquer_abonnements(&self, user: Uuid) -> Result<i64, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/calendriers/abonnes/{user}/revoquer"),
            None,
        )
        .await
    }
}
