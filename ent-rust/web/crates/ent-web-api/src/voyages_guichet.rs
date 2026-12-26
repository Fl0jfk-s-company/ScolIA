//! Désaccord des responsables et guichet papier (socle 42, lot VE-A2) : routes
//! `/voyages/{id}/desaccords/*`, `/voyages/{id}/signataires`, `/voyages/{id}/exigences` et
//! `/voyages/{id}/autorisations/guichet`. Aucune règle ici : le serveur décide des droits, de la
//! qualité du signataire et de la date du coupon.

use chrono::NaiveDate;
use ent_types::voyages::{DesaccordAttenteDto, MatriceExigencesDto, SignatairesParticipantDto};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /voyages/{id}/exigences` : qui manque quoi.
    pub async fn voyage_exigences(&self, id: Uuid) -> Result<MatriceExigencesDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/exigences"), None)
            .await
    }

    /// `POST /voyages/{id}/campagne` : ouvre la campagne d'autorisations.
    pub async fn voyage_campagne_ouvrir(&self, id: Uuid) -> Result<MatriceExigencesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/campagne"),
            Some(json!({ "avec_image": false, "avec_soins": false })),
        )
        .await
    }

    /// `GET /voyages/{id}/desaccords/en-attente` : direction seule.
    pub async fn voyage_desaccords_en_attente(
        &self,
        id: Uuid,
    ) -> Result<Vec<DesaccordAttenteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/desaccords/en-attente"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/desaccords/{pid}/decision` : décision motivée (levée du blocage).
    pub async fn voyage_desaccord_decider(
        &self,
        id: Uuid,
        participant: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/desaccords/{participant}/decision"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /voyages/{id}/signataires` : qui peut signer pour chaque élève.
    pub async fn voyage_signataires(
        &self,
        id: Uuid,
    ) -> Result<Vec<SignatairesParticipantDto>, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/signataires"), None)
            .await
    }

    /// `POST /voyages/{id}/autorisations/guichet` : saisie d'un coupon papier (la date est celle du coupon ;
    /// `scan` : nom et contenu en base64, facultatifs).
    pub async fn voyage_autorisation_guichet(
        &self,
        id: Uuid,
        participant: Uuid,
        decision: &str,
        signataire: Uuid,
        signee_le: NaiveDate,
        scan: Option<(&str, &str)>,
    ) -> Result<MatriceExigencesDto, ApiError> {
        let (scan_nom, scan_base64) = match scan {
            Some((n, c)) => (Some(n), Some(c)),
            None => (None, None),
        };
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/autorisations/guichet"),
            Some(json!({
                "participant_id": participant,
                "code": "autorisation_participation",
                "decision": decision,
                "signataire_personne_id": signataire,
                "signee_le": signee_le,
                "scan_nom": scan_nom,
                "scan_base64": scan_base64,
            })),
        )
        .await
    }
}
