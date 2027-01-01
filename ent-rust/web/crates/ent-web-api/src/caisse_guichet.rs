//! Caisse de guichet (socle 25, lots P1a à P1c) : routes `/paiements/caisses`, `/paiements/sessions`, `/paiements/mouvements`,
//! `/paiements/enveloppes` et `/paiements/remises` d'`ent-api`. Droits (`facturation.lire`, `facturation.gerer`,
//! `facturation.guichet`), plafond des espèces, double comptage et motif d'écart sont décidés par le serveur ; ce client transporte.

use ent_types::paiements_caisse::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /paiements/caisses`.
    pub async fn gch_caisses(&self) -> Result<Vec<CaisseDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/caisses", None).await
    }

    /// `POST /paiements/caisses`.
    pub async fn gch_creer_caisse(&self, b: &CreerCaisseBody) -> Result<CaisseDto, ApiError> {
        self.appel(Methode::Post, "/paiements/caisses", Some(corps(b)?))
            .await
    }

    /// `GET /paiements/caisses/recharges-a-entrer` : recharges de porte-monnaie en espèces pas encore en caisse.
    pub async fn gch_recharges_a_entrer(&self) -> Result<Vec<RechargeAEntrerDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/caisses/recharges-a-entrer", None)
            .await
    }

    /// `POST /paiements/caisses/{id}/archivage`.
    pub async fn gch_archiver_caisse(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/caisses/{id}/archivage"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /paiements/caisses/{id}/ouverture` : ouvre une session (le fond reprend le compté de la précédente).
    pub async fn gch_ouvrir_caisse(&self, id: Uuid) -> Result<SessionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/caisses/{id}/ouverture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /paiements/caisses/{id}/mouvements`.
    pub async fn gch_mouvement(
        &self,
        caisse: Uuid,
        b: &MouvementBody,
    ) -> Result<MouvementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/caisses/{caisse}/mouvements"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /paiements/sessions/{id}`.
    pub async fn gch_session(&self, id: Uuid) -> Result<SessionDto, ApiError> {
        self.appel(Methode::Get, &format!("/paiements/sessions/{id}"), None)
            .await
    }

    /// `GET /paiements/sessions/{id}/journal`.
    pub async fn gch_journal(&self, session: Uuid) -> Result<Vec<MouvementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/sessions/{session}/journal"),
            None,
        )
        .await
    }

    /// `POST /paiements/sessions/{id}/cloture`.
    pub async fn gch_cloturer(
        &self,
        session: Uuid,
        b: &CloturerBody,
    ) -> Result<SessionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/sessions/{session}/cloture"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /paiements/mouvements/{id}/contre-passation`.
    pub async fn gch_contre_passer(
        &self,
        id: Uuid,
        b: &ContrePasserBody,
    ) -> Result<MouvementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/mouvements/{id}/contre-passation"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /paiements/enveloppes`.
    pub async fn gch_enveloppes(&self) -> Result<Vec<EnveloppeDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/enveloppes", None)
            .await
    }

    /// `POST /paiements/enveloppes`.
    pub async fn gch_recevoir_enveloppe(
        &self,
        b: &RecevoirEnveloppeBody,
    ) -> Result<EnveloppeDto, ApiError> {
        self.appel(Methode::Post, "/paiements/enveloppes", Some(corps(b)?))
            .await
    }

    /// `POST /paiements/enveloppes/{id}/reception`.
    pub async fn gch_receptionner_enveloppe(
        &self,
        id: Uuid,
        b: &ReceptionnerEnveloppeBody,
    ) -> Result<EnveloppeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/enveloppes/{id}/reception"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /paiements/enveloppes/{id}/reglement` : relie une enveloppe réceptionnée au règlement saisi.
    pub async fn gch_relier_enveloppe(
        &self,
        id: Uuid,
        reglement_id: Uuid,
    ) -> Result<EnveloppeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/enveloppes/{id}/reglement"),
            Some(corps(&RattacherReglementBody { reglement_id })?),
        )
        .await
    }

    /// `POST /paiements/enveloppes/{id}/annulation`.
    pub async fn gch_annuler_enveloppe(
        &self,
        id: Uuid,
        b: &ContrePasserBody,
    ) -> Result<EnveloppeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/enveloppes/{id}/annulation"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /paiements/remises`.
    pub async fn gch_remises(&self) -> Result<Vec<RemiseDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/remises", None).await
    }

    /// `GET /paiements/remises/{id}` : le bordereau avec ses chèques.
    pub async fn gch_remise(&self, id: Uuid) -> Result<RemiseDto, ApiError> {
        self.appel(Methode::Get, &format!("/paiements/remises/{id}"), None)
            .await
    }

    /// `POST /paiements/remises` : bordereau de remise de chèques (500 au plus).
    pub async fn gch_creer_remise(&self, b: &CreerRemiseBody) -> Result<RemiseDto, ApiError> {
        self.appel(Methode::Post, "/paiements/remises", Some(corps(b)?))
            .await
    }
}
