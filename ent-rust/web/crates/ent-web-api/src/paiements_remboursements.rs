//! Remboursements et crédits (socle 25, lot P7) : routes `/paiements/remboursements/*` d'`ent-api`. Le serveur décide
//! (payeur seul, IBAN du foyer, double validation du lot). Aucun IBAN complet ne revient jamais : seul le masque.

use ent_types::comptabilite_achats::FichierVirementDto;
use ent_types::paiements_recouvrement::DefiSignatureDto;
use ent_types::paiements_remboursements::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paiements/remboursements` : mes crédits (payeur) ou ceux de l'établissement (comptabilité).
    pub async fn remboursements(&self) -> Result<Vec<RemboursementDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/remboursements", None).await
    }

    /// `POST /paiements/remboursements/balayage` : propose les crédits à rembourser.
    pub async fn remboursements_balayage(&self) -> Result<BalayageRemboursementsDto, ApiError> {
        self.appel(Methode::Post, "/paiements/remboursements/balayage", None).await
    }

    /// `POST /paiements/remboursements/credit` : crédit sans pièce source, justification obligatoire.
    pub async fn remboursement_credit(&self, foyer: Uuid, motif_credit: &str, montant_centimes: i64, justification: &str) -> Result<RemboursementDto, ApiError> {
        let c = json!({ "foyer_id": foyer, "motif_credit": motif_credit, "montant_centimes": montant_centimes, "justification": justification });
        self.appel(Methode::Post, "/paiements/remboursements/credit", Some(c)).await
    }

    /// `POST …/{id}/choix` : le payeur choisit virement, chèque ou imputation.
    pub async fn remboursement_choisir(&self, id: Uuid, corps: serde_json::Value) -> Result<RemboursementDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/remboursements/{id}/choix"), Some(corps)).await
    }

    /// `POST …/{id}/refus`.
    pub async fn remboursement_refuser(&self, id: Uuid) -> Result<RemboursementDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/remboursements/{id}/refus"), None).await
    }

    /// `POST …/{id}/annulation` (comptabilité, motif obligatoire).
    pub async fn remboursement_annuler(&self, id: Uuid, motif: &str) -> Result<RemboursementDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/remboursements/{id}/annulation"), Some(json!({ "motif": motif }))).await
    }

    /// `POST …/{id}/cheque` : remise du chèque.
    pub async fn remboursement_cheque(&self, id: Uuid, reference: Option<&str>) -> Result<RemboursementDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/remboursements/{id}/cheque"), Some(json!({ "reference": reference }))).await
    }

    /// `POST …/{id}/signature/demarrage` : défi passkey pour un IBAN saisi.
    pub async fn remboursement_defi(&self, id: Uuid) -> Result<DefiSignatureDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/remboursements/{id}/signature/demarrage"), None).await
    }

    /// `POST …/{id}/signature`.
    pub async fn remboursement_signer(&self, id: Uuid, defi_id: Uuid, credential: serde_json::Value) -> Result<RemboursementDto, ApiError> {
        let c = json!({ "defi_id": defi_id, "credential": credential });
        self.appel(Methode::Post, &format!("/paiements/remboursements/{id}/signature"), Some(c)).await
    }

    /// `GET /paiements/remboursements/lots`.
    pub async fn lots_remboursement(&self) -> Result<Vec<LotRemboursementDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/remboursements/lots", None).await
    }

    /// `POST /paiements/remboursements/lots`.
    pub async fn lot_remboursement_preparer(&self, ids: &[Uuid], date_execution: chrono::NaiveDate) -> Result<LotRemboursementDto, ApiError> {
        let c = json!({ "remboursement_ids": ids, "date_execution": date_execution });
        self.appel(Methode::Post, "/paiements/remboursements/lots", Some(c)).await
    }

    /// Gestes d'un lot : `soumission`, `remise` (référence facultative), `annulation` (motif).
    pub async fn lot_remboursement_geste(&self, id: Uuid, geste: &str, texte: Option<&str>) -> Result<LotRemboursementDto, ApiError> {
        let cle = if geste == "remise" { "reference" } else { "motif" };
        let c = if geste == "soumission" { None } else { Some(json!({ cle: texte })) };
        self.appel(Methode::Post, &format!("/paiements/remboursements/lots/{id}/{geste}"), c).await
    }

    /// `POST …/lots/{id}/validation` : réauthentification par mot de passe (R-CG23).
    pub async fn lot_remboursement_valider(&self, id: Uuid, mot_de_passe: &str) -> Result<LotRemboursementDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/remboursements/lots/{id}/validation"), Some(json!({ "mot_de_passe": mot_de_passe }))).await
    }

    /// `GET …/lots/{id}/fichier` : fichier pain.001 du lot validé.
    pub async fn lot_remboursement_fichier(&self, id: Uuid) -> Result<FichierVirementDto, ApiError> {
        self.appel(Methode::Get, &format!("/paiements/remboursements/lots/{id}/fichier"), None).await
    }
}
