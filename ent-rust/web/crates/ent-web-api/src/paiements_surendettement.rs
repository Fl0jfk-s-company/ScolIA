//! Procédures de surendettement (socle 25, lot P13) : routes `/paiements/surendettement*` d'`ent-api`. Le serveur décide
//! (droits, état de créance figé, exclusion du prélèvement) ; ce client transporte. Aucun IBAN ne transite.

use ent_types::paiements_surendettement::SurendettementDto;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paiements/surendettement?en_cours=…`.
    pub async fn surendettements(
        &self,
        en_cours: bool,
    ) -> Result<Vec<SurendettementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/surendettement?en_cours={en_cours}"),
            None,
        )
        .await
    }

    /// `POST /paiements/surendettement` : déclarer la procédure à la date de recevabilité.
    pub async fn surendettement_declarer(
        &self,
        foyer_id: Uuid,
        commission: &str,
        date_recevabilite: &str,
        date_bodacc: Option<&str>,
    ) -> Result<SurendettementDto, ApiError> {
        let c = serde_json::json!({
            "foyer_id": foyer_id, "commission": commission,
            "date_recevabilite": date_recevabilite, "date_bodacc": date_bodacc,
        });
        self.appel(Methode::Post, "/paiements/surendettement", Some(c))
            .await
    }

    /// `POST /paiements/surendettement/{id}/bodacc`.
    pub async fn surendettement_bodacc(
        &self,
        id: Uuid,
        date_bodacc: &str,
    ) -> Result<SurendettementDto, ApiError> {
        let c = serde_json::json!({ "date_bodacc": date_bodacc });
        self.appel(
            Methode::Post,
            &format!("/paiements/surendettement/{id}/bodacc"),
            Some(c),
        )
        .await
    }

    /// `POST /paiements/surendettement/{id}/decision`.
    pub async fn surendettement_decider(
        &self,
        id: Uuid,
        decision: &str,
        motif: &str,
        perte_centimes: Option<i64>,
        echeancier: Option<ent_types::paiements_surendettement::EcheancierCommissionBody>,
    ) -> Result<SurendettementDto, ApiError> {
        let c = serde_json::json!({ "decision": decision, "motif": motif, "perte_centimes": perte_centimes, "echeancier": echeancier });
        self.appel(
            Methode::Post,
            &format!("/paiements/surendettement/{id}/decision"),
            Some(c),
        )
        .await
    }
}
