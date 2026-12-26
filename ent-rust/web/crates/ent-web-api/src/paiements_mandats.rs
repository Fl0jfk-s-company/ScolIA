//! Mandats SEPA (socle 25, lot P2) : routes `/paiements/mandats/*` d'`ent-api`. Le serveur décide (payeur seul, droits,
//! signature) ; ce client transporte. Aucun IBAN complet ne revient jamais : seul le masque.

use ent_types::paiements_mandats::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

#[derive(serde::Serialize)]
struct CreerCorps<'a> {
    foyer_id: Uuid,
    iban: &'a str,
    bic: Option<&'a str>,
    titulaire: &'a str,
}

impl ApiClient {
    /// `GET /paiements/mandats` : mes mandats (payeur) ou ceux de l'établissement (comptabilité).
    pub async fn mandats(&self) -> Result<Vec<MandatDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/mandats", None).await
    }

    /// `POST /paiements/mandats` : le payeur demande un mandat ; la RUM est attribuée par le serveur.
    pub async fn mandat_creer(
        &self,
        foyer: Uuid,
        iban: &str,
        bic: Option<&str>,
        titulaire: &str,
    ) -> Result<MandatDto, ApiError> {
        let c = CreerCorps {
            foyer_id: foyer,
            iban,
            bic,
            titulaire,
        };
        self.appel(Methode::Post, "/paiements/mandats", Some(corps(&c)?))
            .await
    }

    /// `GET /paiements/mandats/payeurs?foyer_id=` : payeurs du foyer (comptabilité).
    pub async fn mandat_payeurs(&self, foyer: Uuid) -> Result<Vec<PayeurFoyerDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/mandats/payeurs?foyer_id={foyer}"),
            None,
        )
        .await
    }

    /// `POST /paiements/mandats/scan` : dépose au coffre le mandat signé sur papier.
    pub async fn mandat_scan_deposer(
        &self,
        scan: &ScanMandatBody,
    ) -> Result<ScanMandatDto, ApiError> {
        self.appel(Methode::Post, "/paiements/mandats/scan", Some(corps(scan)?))
            .await
    }

    /// `POST /paiements/mandats/papier` : la comptabilité saisit un mandat signé sur papier (scan obligatoire).
    #[allow(clippy::too_many_arguments)]
    pub async fn mandat_papier(
        &self,
        foyer: Uuid,
        payeur: Uuid,
        iban: &str,
        bic: Option<&str>,
        titulaire: &str,
        scan: Uuid,
    ) -> Result<MandatDto, ApiError> {
        let c = serde_json::json!({
            "foyer_id": foyer, "payeur_user_id": payeur, "iban": iban, "bic": bic,
            "titulaire": titulaire, "scan_document_id": scan,
        });
        self.appel(Methode::Post, "/paiements/mandats/papier", Some(c))
            .await
    }

    /// `POST /paiements/mandats/{id}/avenant`.
    pub async fn mandat_avenant(
        &self,
        id: Uuid,
        iban: &str,
        bic: Option<&str>,
        titulaire: &str,
    ) -> Result<MandatDto, ApiError> {
        let c = serde_json::json!({ "iban": iban, "bic": bic, "titulaire": titulaire });
        self.appel(
            Methode::Post,
            &format!("/paiements/mandats/{id}/avenant"),
            Some(c),
        )
        .await
    }

    /// `POST /paiements/mandats/{id}/signature/demarrage` : défi passkey et texte à lire.
    pub async fn mandat_defi(&self, id: Uuid) -> Result<DefiMandatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/mandats/{id}/signature/demarrage"),
            None,
        )
        .await
    }

    /// `POST /paiements/mandats/{id}/signature` : assertion issue du défi.
    pub async fn mandat_signer(
        &self,
        id: Uuid,
        defi_id: Uuid,
        credential: serde_json::Value,
    ) -> Result<MandatDto, ApiError> {
        let c = serde_json::json!({ "defi_id": defi_id, "credential": credential });
        self.appel(
            Methode::Post,
            &format!("/paiements/mandats/{id}/signature"),
            Some(c),
        )
        .await
    }

    /// Gestes d'état : `suspension`, `reactivation`, `revocation` (motif), `invitation`, `controle` (sans motif).
    pub async fn mandat_geste(
        &self,
        id: Uuid,
        geste: &str,
        motif: Option<&str>,
    ) -> Result<MandatDto, ApiError> {
        let c = motif.map(|m| serde_json::json!({ "motif": m }));
        self.appel(
            Methode::Post,
            &format!("/paiements/mandats/{id}/{geste}"),
            c,
        )
        .await
    }

    /// `GET /paiements/mandats/{id}/preuve`.
    pub async fn mandat_preuve(&self, id: Uuid) -> Result<PreuveMandatDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/mandats/{id}/preuve"),
            None,
        )
        .await
    }
}
