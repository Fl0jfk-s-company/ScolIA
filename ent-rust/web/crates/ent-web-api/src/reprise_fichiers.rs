//! Reprise d'un ancien logiciel par fichier tableur : routes `/reprise-fichiers/…`.

use ent_types::reprise_fichiers::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn reprise_colonnes(&self, b: &LireColonnesBody) -> Result<ColonnesLues, ApiError> {
        self.appel(Methode::Post, "/reprise-fichiers/colonnes", corps(b)?)
            .await
    }

    pub async fn reprise_convertir(&self, b: &EssaiBody) -> Result<Converti, ApiError> {
        self.appel(Methode::Post, "/reprise-fichiers/convertir", corps(b)?)
            .await
    }

    pub async fn reprise_essai(&self, b: &EssaiBody) -> Result<RapportLot, ApiError> {
        self.appel(Methode::Post, "/reprise-fichiers/essais", corps(b)?)
            .await
    }

    pub async fn reprise_lots(&self) -> Result<Vec<LotRepriseDto>, ApiError> {
        self.appel(Methode::Get, "/reprise-fichiers/lots", None)
            .await
    }

    pub async fn reprise_rapport(&self, lot: Uuid) -> Result<RapportLot, ApiError> {
        self.appel(Methode::Get, &format!("/reprise-fichiers/lots/{lot}"), None)
            .await
    }

    /// Lignes prêtes ou reprises d'un lot, 100 par page.
    pub async fn reprise_lignes(
        &self,
        lot: Uuid,
        decalage: usize,
    ) -> Result<Vec<LigneLot>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/reprise-fichiers/lots/{lot}/lignes?decalage={decalage}"),
            None,
        )
        .await
    }

    pub async fn reprise_appliquer(&self, lot: Uuid) -> Result<RapportLot, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/reprise-fichiers/lots/{lot}/appliquer"),
            None,
        )
        .await
    }

    pub async fn reprise_annuler(&self, lot: Uuid) -> Result<RapportLot, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/reprise-fichiers/lots/{lot}/annuler"),
            None,
        )
        .await
    }

    pub async fn reprise_comparer_absences(
        &self,
        lot: Uuid,
    ) -> Result<ComparaisonAbsences, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/reprise-fichiers/lots/{lot}/comparaison-absences"),
            None,
        )
        .await
    }

    pub async fn reprise_historique(&self, eleve: Uuid) -> Result<Vec<LigneHistorique>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/reprise-fichiers/eleves/{eleve}/historique"),
            None,
        )
        .await
    }
}
