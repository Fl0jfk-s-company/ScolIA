//! Assiduité (socle 2, lot S2-4) : signalements et décompte. Routes d'`ent-api/src/vie_scolaire.rs`. Les droits
//! (`assiduite.signaler`, `discipline.gerer`) sont vérifiés par le serveur. Les punitions, sanctions et procédures de
//! l'ancienne génération ont été retirées (socle 13, lot D14).

use chrono::NaiveDate;
use ent_types::discipline::{DecompteMoisDto, RegleAssiduiteDto, SignalementDto};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /vs/decompte?mois=` : demi-journées par élève.
    pub async fn decompte_mensuel(&self, mois: NaiveDate) -> Result<DecompteMoisDto, ApiError> {
        self.appel(Methode::Get, &format!("/vs/decompte?mois={mois}"), None)
            .await
    }

    /// `GET /vs/regle-assiduite`.
    pub async fn regle_assiduite(&self) -> Result<RegleAssiduiteDto, ApiError> {
        self.appel(Methode::Get, "/vs/regle-assiduite", None).await
    }

    /// `PUT /vs/regle-assiduite` : nouvelle version datée d'aujourd'hui (direction).
    pub async fn definir_regle_assiduite(
        &self,
        r: &RegleAssiduiteDto,
    ) -> Result<RegleAssiduiteDto, ApiError> {
        let corps = serde_json::to_value(r).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/vs/regle-assiduite", Some(corps))
            .await
    }

    /// `GET /vs/signalements?mois=`.
    pub async fn signalements(&self, mois: NaiveDate) -> Result<Vec<SignalementDto>, ApiError> {
        self.appel(Methode::Get, &format!("/vs/signalements?mois={mois}"), None)
            .await
    }

    /// `POST /vs/signalements/proposer` : le CPE propose les élèves au seuil du mois.
    pub async fn proposer_signalements(
        &self,
        mois: NaiveDate,
    ) -> Result<Vec<SignalementDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/vs/signalements/proposer",
            Some(json!({ "mois": mois })),
        )
        .await
    }

    /// `POST /vs/signalements/{id}/decider` (`valider` | `refuser` | `emettre`).
    pub async fn decider_signalement(
        &self,
        id: Uuid,
        action: &str,
    ) -> Result<SignalementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/vs/signalements/{id}/decider"),
            Some(json!({ "action": action })),
        )
        .await
    }
}
