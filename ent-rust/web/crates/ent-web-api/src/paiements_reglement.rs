//! Règlements, reçus et quittances (socle 25, lot P1d) : routes `/paiements/reglements*`, `/paiements/recus/*` et
//! `/paiements/mes-recus` d'`ent-api`. Le serveur décide (droits, verrou du compte, plafond des espèces, imputation, remise en
//! banque) ; ce client transporte. Montants en centimes.

use ent_types::paiements_reglement::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST /paiements/reglements` : règlement du foyer, imputé, avec son reçu et les quittances des pièces soldées.
    pub async fn reglement_encaisser(
        &self,
        b: &EncaisserBody,
    ) -> Result<EncaissementDto, ApiError> {
        self.appel(Methode::Post, "/paiements/reglements", Some(corps(b)?))
            .await
    }

    /// `POST /paiements/reglements/serie` : chèques en série, total contrôlé contre le bordereau.
    pub async fn reglements_serie(&self, b: &SerieBody) -> Result<SerieDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/reglements/serie",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /paiements/reglements/{id}/annulation`.
    pub async fn reglement_annuler(
        &self,
        id: Uuid,
        b: &AnnulerReglementBody,
    ) -> Result<AnnulationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/reglements/{id}/annulation"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /paiements/reglements` : les plus récents, ou ceux d'un foyer.
    pub async fn reglements_liste(
        &self,
        foyer: Option<Uuid>,
    ) -> Result<Vec<ReglementListeDto>, ApiError> {
        let chemin = match foyer {
            Some(f) => format!("/paiements/reglements?foyer_id={f}"),
            None => "/paiements/reglements".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /paiements/reglements?a_remettre=…` : chèques pas encore remis en banque (`cheque`) ou espèces pas encore en caisse
    /// (`especes`), les plus anciens d'abord.
    pub async fn reglements_a_remettre(
        &self,
        moyen: &str,
    ) -> Result<Vec<ReglementListeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/reglements?a_remettre={moyen}"),
            None,
        )
        .await
    }

    /// `GET /paiements/reglements/{id}/recus` : reçu, quittances et pièces d'annulation.
    pub async fn reglement_recus(&self, id: Uuid) -> Result<Vec<RecuDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/reglements/{id}/recus"),
            None,
        )
        .await
    }

    /// `GET /paiements/mes-recus` : les reçus des comptes dont la personne est payeuse.
    pub async fn mes_recus(&self) -> Result<Vec<RecuDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/mes-recus", None).await
    }
}
