//! Engagement des familles dans leur espace (socle 42, lot VE-A) : routes `/voyages-engagements` et
//! `/voyages/{id}/engagement/*`. Aucune règle ici : le serveur décide des droits, des états et du
//! cloisonnement.

use ent_types::voyages::{
    ApercuEngagementDto, EngagementFamilleDto, EtatEngagementDto, LigneSuiviEngagementDto,
    RevoqueesDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /voyages-engagements` : sorties à signer (ou déjà signées) pour mes enfants.
    pub async fn voyages_engagements(&self) -> Result<Vec<EngagementFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/voyages-engagements", None).await
    }

    /// `GET /voyages/{id}/engagement/{participant}` : lecture (le serveur trace l'ouverture).
    pub async fn voyage_engagement_lire(
        &self,
        id: Uuid,
        participant: Uuid,
    ) -> Result<EngagementFamilleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/engagement/{participant}"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/engagement/{participant}/signer` : `accepte` ou `refuse`, avec le prix affiché
    /// (le serveur refuse un accord donné sur un prix qui a changé).
    pub async fn voyage_engagement_signer(
        &self,
        id: Uuid,
        participant: Uuid,
        decision: &str,
        prix_centimes: Option<i64>,
    ) -> Result<EtatEngagementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/engagement/{participant}/signer"),
            Some(json!({ "decision": decision, "prix_centimes": prix_centimes })),
        )
        .await
    }

    /// `GET …/calendrier` : fichier `.ics` de la sortie.
    pub async fn voyage_engagement_ics(
        &self,
        id: Uuid,
        participant: Uuid,
    ) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!(
                "/voyages/{id}/engagement/{participant}/calendrier"
            )),
            self.auth(),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// `GET /voyages/{id}/engagement/apercu`.
    pub async fn voyage_engagement_apercu(
        &self,
        id: Uuid,
    ) -> Result<ApercuEngagementDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/engagement/apercu"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/engagement/envoyer` : n'écrit que si `confirme`.
    pub async fn voyage_engagement_envoyer(
        &self,
        id: Uuid,
        confirme: bool,
    ) -> Result<ApercuEngagementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/engagement/envoyer"),
            Some(json!({ "confirme": confirme })),
        )
        .await
    }

    /// `GET /voyages/{id}/engagement/suivi`.
    pub async fn voyage_engagement_suivi(
        &self,
        id: Uuid,
    ) -> Result<Vec<LigneSuiviEngagementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/engagement/suivi"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/engagement/revoquer` : un participant, ou toute la sortie si absent.
    pub async fn voyage_engagement_revoquer(
        &self,
        id: Uuid,
        participant: Option<Uuid>,
    ) -> Result<RevoqueesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/engagement/revoquer"),
            Some(json!({ "participant_id": participant })),
        )
        .await
    }

    /// `POST …/opposition` : je m'oppose (l'autre responsable a déjà accepté) ; la direction tranche.
    pub async fn voyage_engagement_opposer(
        &self,
        id: Uuid,
        participant: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/engagement/{participant}/opposition"),
            Some(json!({})),
        )
        .await
    }
}
