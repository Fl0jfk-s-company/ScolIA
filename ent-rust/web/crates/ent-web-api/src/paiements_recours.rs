//! Recours contre un co-signataire solidaire (socle 25, P13) : routes `/paiements/recours-cosignataires*` d'`ent-api`. Le
//! serveur décide (droits, conditions, gel) ; ce client transporte.

use ent_types::paiements_recours::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/paiements/recours-cosignataires";

impl ApiClient {
    pub async fn recours_cosignataires(&self) -> Result<RecoursEtatDto, ApiError> {
        self.appel(Methode::Get, BASE, None).await
    }

    pub async fn recours_proposer(&self, b: &ProposerRecoursBody) -> Result<RecoursDto, ApiError> {
        self.appel(Methode::Post, BASE, Some(serde_json::json!(b)))
            .await
    }

    pub async fn recours_decider(
        &self,
        id: Uuid,
        b: &DeciderRecoursBody,
    ) -> Result<RecoursDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/{id}/decision"),
            Some(serde_json::json!(b)),
        )
        .await
    }

    pub async fn recours_aviser(
        &self,
        id: Uuid,
        b: &AviserRecoursBody,
    ) -> Result<RecoursDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/{id}/avis"),
            Some(serde_json::json!(b)),
        )
        .await
    }

    pub async fn recours_annuler(
        &self,
        id: Uuid,
        b: &AnnulerRecoursBody,
    ) -> Result<RecoursDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/{id}/annulation"),
            Some(serde_json::json!(b)),
        )
        .await
    }

    pub async fn recours_deces(&self, b: &DecesCosignataireBody) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("{BASE}/deces"),
            Some(serde_json::json!(b)),
        )
        .await
        .map(|_| ())
    }
}
