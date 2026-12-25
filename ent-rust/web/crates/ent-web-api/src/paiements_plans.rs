//! Plans d'apurement, dossiers de recouvrement et tableau des impayés (socle 25, lots P6b et P6c) : routes `/paiements/plans`,
//! `/paiements/mes-plans`, `/paiements/dossiers` et `/paiements/tableau-impayes` d'`ent-api`. Le serveur décide (droits, N3,
//! signature par le seul payeur, cloisonnement) ; ce client transporte.

use ent_types::paiements_plans::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn plans_apurement(&self) -> Result<Vec<PlanDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/plans", None).await
    }

    pub async fn plan_proposer(
        &self,
        foyer: Uuid,
        nb: i32,
        premiere: &str,
    ) -> Result<PlanDto, ApiError> {
        let c = serde_json::json!({ "foyer_id": foyer, "nb_echeances": nb, "premiere_echeance": premiere });
        self.appel(Methode::Post, "/paiements/plans", Some(c)).await
    }

    pub async fn plan_retenir(&self, id: Uuid) -> Result<PlanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/plans/{id}/retenue"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn plan_refuser(&self, id: Uuid, motif: &str) -> Result<PlanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/plans/{id}/refus"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn plan_revoquer(&self, id: Uuid, motif: &str) -> Result<PlanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/plans/{id}/revocation"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn plan_maintenir(&self, id: Uuid, motif: &str) -> Result<PlanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/plans/{id}/maintien"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn plans_evaluer(&self) -> Result<RapportEvaluationPlansDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/plans/evaluation",
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn mes_plans(&self) -> Result<Vec<PlanDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/mes-plans", None).await
    }

    pub async fn mon_plan_demander(
        &self,
        foyer: Uuid,
        nb: i32,
        premiere: &str,
    ) -> Result<PlanDto, ApiError> {
        let c = serde_json::json!({ "foyer_id": foyer, "nb_echeances": nb, "premiere_echeance": premiere });
        self.appel(Methode::Post, "/paiements/mes-plans/demande", Some(c))
            .await
    }

    pub async fn mon_plan_signer(&self, id: Uuid, sha: &str) -> Result<PlanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/mes-plans/{id}/signature"),
            Some(serde_json::json!({ "texte_sha256": sha })),
        )
        .await
    }

    pub async fn mon_plan_refuser(&self, id: Uuid) -> Result<PlanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/mes-plans/{id}/refus"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn dossiers_recouvrement(&self) -> Result<Vec<DossierDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/dossiers", None).await
    }

    pub async fn dossier_preparer(
        &self,
        foyer: Uuid,
        nature: &str,
        pieces: Option<&str>,
        note: Option<&str>,
    ) -> Result<DossierDto, ApiError> {
        let c = serde_json::json!({ "foyer_id": foyer, "nature": nature, "pieces": pieces, "note": note });
        self.appel(Methode::Post, "/paiements/dossiers", Some(c))
            .await
    }

    pub async fn dossier_decider(&self, id: Uuid, motif: &str) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/dossiers/{id}/decision"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn dossier_envoyer(
        &self,
        id: Uuid,
        mode: &str,
        reference: &str,
    ) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/dossiers/{id}/envoi"),
            Some(serde_json::json!({ "mode": mode, "reference": reference })),
        )
        .await
    }

    pub async fn dossier_clore(&self, id: Uuid, issue: &str) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/dossiers/{id}/cloture"),
            Some(serde_json::json!({ "issue": issue })),
        )
        .await
    }

    pub async fn dossiers_purger(&self) -> Result<RapportPurgeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/dossiers/purge",
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn tableau_impayes(&self) -> Result<TableauImpayesDto, ApiError> {
        self.appel(Methode::Get, "/paiements/tableau-impayes", None)
            .await
    }
}
