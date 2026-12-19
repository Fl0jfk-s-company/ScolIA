//! Socle 49 (paie), RH-W6 : régimes d'engagement (RH23) et états vers les payeurs externes (RH24), routes `/rh/regimes/*`,
//! `/rh/engagements/{id}/regimes`, `/rh/payeurs`, `/rh/etats/*` d'`ent-api`, inchangées. Types d'`ent-types::paie_rh`.

use chrono::NaiveDate;
use ent_types::paie_rh::{
    ControleEtatDto, EffectifRegimeDto, EngagementARevoirDto, EtatPayeurDto, PayeurExterneDto,
    RegimeEngagementDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /rh/regimes/a-revoir` : engagements sans régime ou dont le régime proposé attend confirmation.
    pub async fn rh_regimes_a_revoir(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<EngagementARevoirDto>, ApiError> {
        self.appel(Methode::Get, &format!("/rh/regimes/a-revoir?au={au}"), None)
            .await
    }

    /// `GET /rh/engagements/{id}/regimes` : les régimes d'un engagement.
    pub async fn rh_regimes_engagement(
        &self,
        engagement: Uuid,
    ) -> Result<Vec<RegimeEngagementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/engagements/{engagement}/regimes"),
            None,
        )
        .await
    }

    /// `POST /rh/regimes/{id}/confirmation` : confirme un régime proposé (`rh.regime.confirmer`).
    pub async fn rh_confirmer_regime(&self, id: Uuid) -> Result<RegimeEngagementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/regimes/{id}/confirmation"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /rh/regimes/effectifs` : effectifs par régime, masqués sous le seuil de diffusion.
    pub async fn rh_effectifs_par_regime(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<EffectifRegimeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/regimes/effectifs?au={au}"),
            None,
        )
        .await
    }

    /// `GET /rh/payeurs` : les payeurs externes déclarés.
    pub async fn rh_payeurs(&self) -> Result<Vec<PayeurExterneDto>, ApiError> {
        self.appel(Methode::Get, "/rh/payeurs", None).await
    }

    /// `GET /rh/etats/du-mois` : les états d'un mois (premier jour du mois).
    pub async fn rh_etats_du_mois(&self, mois: NaiveDate) -> Result<Vec<EtatPayeurDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/etats/du-mois?mois={mois}"),
            None,
        )
        .await
    }

    /// `GET /rh/etats/{id}/controle` : anomalies relevées sur un état.
    pub async fn rh_controler_etat(&self, id: Uuid) -> Result<Vec<ControleEtatDto>, ApiError> {
        self.appel(Methode::Get, &format!("/rh/etats/{id}/controle"), None)
            .await
    }

    /// `POST /rh/etats/{id}/arret` : arrête et signe l'état (`rh.etat.arreter`).
    pub async fn rh_arreter_etat(&self, id: Uuid) -> Result<EtatPayeurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/etats/{id}/arret"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /rh/etats/{id}/remise` : note la remise de l'état au payeur (`rh.etats.exporter`).
    pub async fn rh_remettre_etat(&self, id: Uuid) -> Result<EtatPayeurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/etats/{id}/remise"),
            Some(json!({})),
        )
        .await
    }
}
