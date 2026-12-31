//! Établissement public (socle 25, lot P14) : routes `/paiements/public/*` d'`ent-api`. Le serveur décide (régime public,
//! droits, ordonnateur jamais régisseur, décision de poursuite) ; ce client transporte. Aucun IBAN ne transite.

use chrono::NaiveDate;
use ent_types::paiements_public::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paiements/public/regie`.
    pub async fn regie(&self) -> Result<RegieDto, ApiError> {
        self.appel(Methode::Get, "/paiements/public/regie", None)
            .await
    }

    /// `POST /paiements/public/regie/nomination` : l'acteur est l'agent comptable qui agrée.
    pub async fn regie_nommer(
        &self,
        regisseur_id: Uuid,
        plafond_encaisse_centimes: i64,
    ) -> Result<NominationDto, ApiError> {
        let c = serde_json::json!({ "regisseur_id": regisseur_id, "plafond_encaisse_centimes": plafond_encaisse_centimes });
        self.appel(Methode::Post, "/paiements/public/regie/nomination", Some(c))
            .await
    }

    /// `POST /paiements/public/regie/fin`.
    pub async fn regie_fin(&self) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/paiements/public/regie/fin", None)
            .await
    }

    /// `POST /paiements/public/regie/versements`.
    pub async fn regie_verser(
        &self,
        montant_centimes: i64,
        bordereau: &str,
    ) -> Result<VersementRegieDto, ApiError> {
        let c = serde_json::json!({ "montant_centimes": montant_centimes, "bordereau": bordereau });
        self.appel(Methode::Post, "/paiements/public/regie/versements", Some(c))
            .await
    }

    /// `GET /paiements/public/transmissions`.
    pub async fn transmissions_comptable(&self) -> Result<Vec<TransmissionDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/public/transmissions", None)
            .await
    }

    /// `POST /paiements/public/transmissions`.
    pub async fn transmission_proposer(&self, foyer_id: Uuid) -> Result<TransmissionDto, ApiError> {
        let c = serde_json::json!({ "foyer_id": foyer_id });
        self.appel(Methode::Post, "/paiements/public/transmissions", Some(c))
            .await
    }

    /// `POST /paiements/public/transmissions/{id}/decision` : `autoriser` ou `non_valeur`.
    pub async fn transmission_decider(
        &self,
        id: Uuid,
        decision: &str,
        motif: &str,
    ) -> Result<TransmissionDto, ApiError> {
        let c = serde_json::json!({ "decision": decision, "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/paiements/public/transmissions/{id}/decision"),
            Some(c),
        )
        .await
    }

    /// `GET /paiements/public/organismes`.
    pub async fn organismes_attente(&self) -> Result<Vec<OrganismeAttenteDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/public/organismes", None)
            .await
    }

    /// `POST /paiements/public/organismes`.
    pub async fn organisme_attendre(
        &self,
        organisme: &str,
        objet: &str,
        montant_centimes: i64,
        mandatement_attendu_le: NaiveDate,
        facture_numero: Option<&str>,
    ) -> Result<OrganismeAttenteDto, ApiError> {
        let c = serde_json::json!({
            "organisme": organisme, "objet": objet, "montant_centimes": montant_centimes,
            "mandatement_attendu_le": mandatement_attendu_le, "facture_numero": facture_numero,
        });
        self.appel(Methode::Post, "/paiements/public/organismes", Some(c))
            .await
    }

    /// `POST /paiements/public/organismes/{id}/recu`.
    pub async fn organisme_recu(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/public/organismes/{id}/recu"),
            None,
        )
        .await
    }
}
