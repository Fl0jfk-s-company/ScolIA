//! Report d'échéance et prévenance demandés par la famille (socle 25, PAY-216 et PAY-217). Le serveur décide ; ce client
//! transporte.

use ent_types::paiements_demandes::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn mes_demandes_paiement(&self) -> Result<MesDemandesDto, ApiError> {
        self.appel(Methode::Get, "/paiements/mes-demandes", None)
            .await
    }

    pub async fn demander_paiement(&self, b: &DemanderBody) -> Result<MesDemandesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/mes-demandes",
            Some(serde_json::json!(b)),
        )
        .await
    }

    pub async fn demandes_paiement(&self) -> Result<Vec<DemandeDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/demandes", None).await
    }

    pub async fn demande_paiement_decider(
        &self,
        id: Uuid,
        accepter: bool,
        reponse: &str,
        date_retenue: Option<chrono::NaiveDate>,
    ) -> Result<Vec<DemandeDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/demandes/{id}/decision"),
            Some(serde_json::json!({ "accepter": accepter, "reponse": reponse, "date_retenue": date_retenue })),
        )
        .await
    }

    pub async fn demande_paiement_lever(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<Vec<DemandeDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/demandes/{id}/levee"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn demandes_reglage(&self) -> Result<ReglageDemandesDto, ApiError> {
        self.appel(Methode::Get, "/paiements/demandes/reglage", None)
            .await
    }

    pub async fn demandes_regler(
        &self,
        r: &ReglageDemandesDto,
    ) -> Result<ReglageDemandesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/demandes/reglage",
            Some(serde_json::json!(r)),
        )
        .await
    }
}
