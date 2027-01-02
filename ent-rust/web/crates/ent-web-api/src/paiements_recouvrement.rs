//! Situations de recouvrement, crédits et remboursements (socle 25, lots P6a et P7) : routes `/paiements/situations`,
//! `/paiements/alertes-prescription`, `/paiements/credits`, `/paiements/remboursements` et `/paiements/mes-credits` d'`ent-api`.
//! Le serveur décide (droits, N3, seconde validation, cloisonnement) ; ce client transporte. Aucun IBAN en clair ne revient.

use ent_types::paiements_recouvrement::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn situations_recouvrement(
        &self,
        ouvertes: bool,
    ) -> Result<Vec<SituationDto>, ApiError> {
        let chemin = if ouvertes {
            "/paiements/situations?ouvertes=true"
        } else {
            "/paiements/situations"
        };
        self.appel(Methode::Get, chemin, None).await
    }

    pub async fn situation_ouvrir(
        &self,
        foyer: Uuid,
        code: &str,
        motif: &str,
    ) -> Result<SituationDto, ApiError> {
        let c = serde_json::json!({ "foyer_id": foyer, "code": code, "motif": motif });
        self.appel(Methode::Post, "/paiements/situations", Some(c))
            .await
    }

    pub async fn situation_clore(&self, id: Uuid, motif: &str) -> Result<SituationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/situations/{id}/cloture"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn alertes_prescription(&self) -> Result<Vec<AlertePrescriptionDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/alertes-prescription", None)
            .await
    }

    pub async fn credits_registre(&self) -> Result<Vec<CreditDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/credits", None).await
    }

    pub async fn credits_reprise(&self) -> Result<RapportCreditsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/credits/reprise",
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn credit_creer(
        &self,
        foyer: Uuid,
        origine: &str,
        montant_centimes: i64,
        motif: &str,
    ) -> Result<CreditDto, ApiError> {
        let c = serde_json::json!({ "foyer_id": foyer, "origine": origine, "montant_centimes": montant_centimes, "motif": motif });
        self.appel(Methode::Post, "/paiements/credits", Some(c))
            .await
    }

    /// `GET /paiements/cautions/{foyer}`.
    pub async fn caution_foyer(&self, foyer: Uuid) -> Result<CautionFoyerDto, ApiError> {
        self.appel(Methode::Get, &format!("/paiements/cautions/{foyer}"), None)
            .await
    }

    /// `POST /paiements/cautions/declarations`.
    pub async fn caution_declarer(
        &self,
        foyer: Uuid,
        montant_centimes: i64,
        motif: &str,
    ) -> Result<CautionFoyerDto, ApiError> {
        let c = serde_json::json!({ "foyer_id": foyer, "montant_centimes": montant_centimes, "motif": motif });
        self.appel(Methode::Post, "/paiements/cautions/declarations", Some(c))
            .await
    }

    /// `POST /paiements/cautions/declarations/{id}/annulation`.
    pub async fn caution_annuler_declaration(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<CautionFoyerDto, ApiError> {
        let c = serde_json::json!({ "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/paiements/cautions/declarations/{id}/annulation"),
            Some(c),
        )
        .await
    }

    /// `POST /paiements/credits/dormants` : la famille est partie, le délai de restitution court.
    pub async fn credits_dormants(&self, foyer: Uuid) -> Result<Vec<CreditDto>, ApiError> {
        let c = serde_json::json!({ "foyer_id": foyer });
        self.appel(Methode::Post, "/paiements/credits/dormants", Some(c))
            .await
    }

    pub async fn bourses_a_verser(&self) -> Result<Vec<BourseAVerserDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/bourses-a-verser", None)
            .await
    }

    pub async fn bourse_verser(&self, nature: &str, source: Uuid) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/bourses-a-verser",
            Some(serde_json::json!({ "nature": nature, "source_id": source })),
        )
        .await
    }

    /// Second regard sur un crédit saisi à la main.
    pub async fn credit_valider(&self, credit: Uuid) -> Result<CreditDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/credits/{credit}/validation"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn remboursement_demander(
        &self,
        credit: Uuid,
        mode: &str,
    ) -> Result<RemboursementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/credits/{credit}/remboursement"),
            Some(serde_json::json!({ "mode": mode })),
        )
        .await
    }

    pub async fn remboursement_valider(&self, id: Uuid) -> Result<RemboursementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/remboursements/{id}/validation"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn remboursement_remettre(
        &self,
        id: Uuid,
        reference: &str,
    ) -> Result<RemboursementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/remboursements/{id}/remise"),
            Some(serde_json::json!({ "reference": reference })),
        )
        .await
    }

    pub async fn remboursement_executer(
        &self,
        id: Uuid,
        execute_le: &str,
        mention: Option<&str>,
    ) -> Result<RemboursementDto, ApiError> {
        let c = serde_json::json!({ "execute_le": execute_le, "mention": mention });
        self.appel(
            Methode::Post,
            &format!("/paiements/remboursements/{id}/execution"),
            Some(c),
        )
        .await
    }

    pub async fn remboursement_annuler(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<RemboursementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/remboursements/{id}/annulation"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    /// Rejet constaté sur le relevé : le montant revient au crédit de la famille.
    pub async fn remboursement_rejeter(
        &self,
        id: Uuid,
        rejete_le: &str,
        motif: &str,
    ) -> Result<RemboursementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/remboursements/{id}/rejet"),
            Some(serde_json::json!({ "rejete_le": rejete_le, "motif": motif })),
        )
        .await
    }

    /// `GET /paiements/mes-credits` : mes crédits (payeur), IBAN masqué.
    pub async fn mes_credits(&self) -> Result<Vec<CreditFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/mes-credits", None)
            .await
    }

    pub async fn mon_credit_imputer(
        &self,
        credit: Uuid,
        facture: Uuid,
    ) -> Result<ImputationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/mes-credits/{credit}/imputation"),
            Some(serde_json::json!({ "facture_id": facture })),
        )
        .await
    }

    pub async fn mon_credit_rembourser(
        &self,
        credit: Uuid,
        mode: &str,
    ) -> Result<RemboursementFamilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/mes-credits/{credit}/remboursement"),
            Some(serde_json::json!({ "mode": mode })),
        )
        .await
    }
}
