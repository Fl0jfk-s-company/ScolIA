//! Relances graduées et plans d'apurement (socle 25, lots P6a et P6b) : routes `/paiements/recouvrement/*` et
//! `/paiements/plans/*` d'`ent-api`. Le serveur décide (droits, paliers réservés à la direction, signature) ; ce client
//! transporte. Aucun frais de relance n'existe.

use chrono::NaiveDate;
use ent_types::paiements_recouvrement::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn motif(m: Option<&str>) -> Option<serde_json::Value> {
    m.map(|m| json!({ "motif": m }))
}

impl ApiClient {
    /// `GET /paiements/recouvrement/dossiers` : dossiers de recouvrement (comptabilité).
    pub async fn recouvrement_dossiers(&self) -> Result<Vec<DossierRecouvrementDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/recouvrement/dossiers", None).await
    }

    /// `POST /paiements/recouvrement/balayage` : propose les relances du jour ; n'envoie rien.
    pub async fn recouvrement_balayage(&self) -> Result<BalayageRelancesDto, ApiError> {
        self.appel(Methode::Post, "/paiements/recouvrement/balayage", None).await
    }

    /// `GET /paiements/recouvrement/mes-relances` : relances envoyées au payeur et ses plans.
    pub async fn mes_relances(&self) -> Result<MesRelancesDto, ApiError> {
        self.appel(Methode::Get, "/paiements/recouvrement/mes-relances", None).await
    }

    /// `POST …/relances/{id}/envoi` : un humain décide l'envoi (jamais automatique).
    pub async fn relance_envoyer(&self, id: Uuid, m: Option<&str>) -> Result<RelanceParcoursDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/recouvrement/relances/{id}/envoi"), motif(m)).await
    }

    /// `POST …/relances/{id}/annulation`.
    pub async fn relance_annuler(&self, id: Uuid, m: &str) -> Result<RelanceParcoursDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/recouvrement/relances/{id}/annulation"), Some(json!({ "motif": m }))).await
    }

    /// `GET /paiements/recouvrement/situations`.
    pub async fn situations(&self) -> Result<Vec<SituationDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/recouvrement/situations", None).await
    }

    /// `POST /paiements/recouvrement/situations` : la comptabilité choisit la situation d'un foyer.
    pub async fn situation_poser(&self, foyer: Uuid, code: &str, m: &str, debut: Option<NaiveDate>) -> Result<SituationDto, ApiError> {
        let c = json!({ "foyer_id": foyer, "code": code, "motif": m, "debut_le": debut });
        self.appel(Methode::Post, "/paiements/recouvrement/situations", Some(c)).await
    }

    /// `POST …/situations/{id}/fin`.
    pub async fn situation_clore(&self, id: Uuid, m: Option<&str>) -> Result<SituationDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/recouvrement/situations/{id}/fin"), motif(m)).await
    }

    /// `GET /paiements/plans` : mes plans (payeur) ou ceux de l'établissement (comptabilité).
    pub async fn plans(&self) -> Result<Vec<PlanDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/plans", None).await
    }

    /// `POST /paiements/plans/demande` : le payeur demande un plan.
    pub async fn plan_demander(&self, foyer: Uuid, mensuel_centimes: i64, jour: i16, message: Option<&str>) -> Result<PlanDto, ApiError> {
        let c = json!({ "foyer_id": foyer, "mensuel_centimes": mensuel_centimes, "jour": jour, "message": message });
        self.appel(Methode::Post, "/paiements/plans/demande", Some(c)).await
    }

    /// `POST /paiements/plans` : la comptabilité propose un plan.
    pub async fn plan_proposer(&self, c: serde_json::Value) -> Result<PlanDto, ApiError> {
        self.appel(Methode::Post, "/paiements/plans", Some(c)).await
    }

    /// `POST /paiements/plans/suivi` : suit les échéances ; propose une révocation, ne révoque jamais seul.
    pub async fn plans_suivi(&self) -> Result<BalayagePlansDto, ApiError> {
        self.appel(Methode::Post, "/paiements/plans/suivi", None).await
    }

    /// `POST …/plans/{id}/signature/demarrage` : défi passkey et texte à lire.
    pub async fn plan_defi(&self, id: Uuid) -> Result<DefiSignatureDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/plans/{id}/signature/demarrage"), None).await
    }

    /// `POST …/plans/{id}/signature`.
    pub async fn plan_signer(&self, id: Uuid, defi_id: Uuid, credential: serde_json::Value) -> Result<PlanDto, ApiError> {
        let c = json!({ "defi_id": defi_id, "credential": credential });
        self.appel(Methode::Post, &format!("/paiements/plans/{id}/signature"), Some(c)).await
    }

    /// `GET …/plans/{id}/preuve`.
    pub async fn plan_preuve(&self, id: Uuid) -> Result<PreuveSignatureDto, ApiError> {
        self.appel(Methode::Get, &format!("/paiements/plans/{id}/preuve"), None).await
    }

    /// Décisions sur un plan : `refus`, `annulation`, `revocation`, `maintien`.
    pub async fn plan_decision(&self, id: Uuid, decision: &str, m: Option<&str>) -> Result<PlanDto, ApiError> {
        self.appel(Methode::Post, &format!("/paiements/plans/{id}/{decision}"), motif(m)).await
    }
}
