//! Clés et casiers (socle 44, lot RM5) : routes `/materiel/cles*` et `/materiel/casiers*` d'`ent-api`.

use ent_types::materiel_cles::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn cles_tableau(&self) -> Result<TableauClesDto, ApiError> {
        self.appel(Methode::Get, "/materiel/cles", None).await
    }

    pub async fn cles_miennes(&self) -> Result<MesClesDto, ApiError> {
        self.appel(Methode::Get, "/materiel/cles/moi", None).await
    }

    pub async fn cles_reglage(&self, s: &ReglageClesDto) -> Result<ReglageClesDto, ApiError> {
        self.appel(Methode::Post, "/materiel/cles/reglage", Some(corps(s)?))
            .await
    }

    pub async fn cles_serrure_creer(&self, s: &SerrureSaisieDto) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/materiel/cles/serrures", Some(corps(s)?))
            .await
    }

    pub async fn cles_creer(&self, s: &CleSaisieDto) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/materiel/cles", Some(corps(s)?))
            .await
    }

    pub async fn cles_trousseau(&self, s: &TrousseauSaisieDto) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/materiel/cles/trousseaux", Some(corps(s)?))
            .await
    }

    pub async fn cles_remettre(&self, s: &RemiseSaisieDto) -> Result<Vec<Uuid>, ApiError> {
        self.appel(Methode::Post, "/materiel/cles/remises", Some(corps(s)?))
            .await
    }

    pub async fn cles_accuser(&self, pret_id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/cles/remises/{pret_id}/recue"),
            None,
        )
        .await
    }

    pub async fn cles_perte_declarer(&self, s: &PerteSaisieDto) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/materiel/cles/pertes", Some(corps(s)?))
            .await
    }

    pub async fn cles_perte_decider(&self, id: Uuid, decision: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/cles/pertes/{id}/decision"),
            Some(json!({ "decision": decision })),
        )
        .await
    }

    pub async fn casiers_tableau(&self) -> Result<TableauCasiersDto, ApiError> {
        self.appel(Methode::Get, "/materiel/casiers", None).await
    }

    pub async fn casiers_creer(&self, s: &CasiersSaisieDto) -> Result<LotCasiersDto, ApiError> {
        self.appel(Methode::Post, "/materiel/casiers", Some(corps(s)?))
            .await
    }

    pub async fn casiers_personnes(
        &self,
        public: &str,
        q: &str,
    ) -> Result<Vec<(Uuid, String)>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/materiel/casiers/personnes?public={public}&q={}",
                crate::voyages::encoder(q.trim())
            ),
            None,
        )
        .await
    }

    pub async fn casiers_etat(&self, id: Uuid, s: &CasierEtatDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/casiers/{id}/etat"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn casiers_attribuer(
        &self,
        casier_id: Uuid,
        s: &AttributionSaisieDto,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/casiers/{casier_id}/attribuer"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn casiers_liberer(
        &self,
        attribution_id: Uuid,
        s: &LiberationSaisieDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/casiers/attributions/{attribution_id}/liberer"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn casiers_attribuer_classe(
        &self,
        classe_id: Uuid,
    ) -> Result<LotCasiersDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/casiers/classes/{classe_id}/attribuer"),
            None,
        )
        .await
    }
}
