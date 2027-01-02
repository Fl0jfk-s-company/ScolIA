//! Engagement des familles dans leur espace (socle 42, lot VE-A) : routes `/voyages-engagements` et
//! `/voyages/{id}/engagement/*`. Aucune règle ici : le serveur décide des droits, des états et du
//! cloisonnement.

use ent_types::voyages::{
    ApercuEngagementDto, DocumentDto, EngagementFamilleDto, EtatEngagementDto, EtatInscriptionsDto,
    LigneSuiviEngagementDto, MessagesLusDto, RevoqueesDto,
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

    /// `GET …/pdf` : ma réponse signée.
    pub async fn voyage_engagement_pdf(
        &self,
        id: Uuid,
        participant: Uuid,
    ) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/voyages/{id}/engagement/{participant}/pdf")),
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

    /// `GET /voyages/{id}/inscriptions` : état de la clôture.
    pub async fn voyage_inscriptions_etat(
        &self,
        id: Uuid,
    ) -> Result<EtatInscriptionsDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/inscriptions"), None)
            .await
    }

    /// Envoi confirmé à la comptabilité ; rend le nombre de comptes prévenus.
    pub async fn voyage_prevenir_compta(&self, id: Uuid) -> Result<i64, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/voyages/{id}/inscriptions/prevenir-comptabilite"),
                Some(serde_json::json!({ "confirme": true })),
            )
            .await?;
        Ok(v["comptes"].as_i64().unwrap_or(0))
    }

    /// `POST /voyages/{id}/inscriptions/cloture` : clôture anticipée.
    pub async fn voyage_inscriptions_cloturer(
        &self,
        id: Uuid,
    ) -> Result<EtatInscriptionsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/inscriptions/cloture"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /voyages/{id}/inscriptions/reouverture`.
    pub async fn voyage_inscriptions_rouvrir(
        &self,
        id: Uuid,
    ) -> Result<EtatInscriptionsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/inscriptions/reouverture"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /voyages/{id}/liste-officielle/pdf` : liste officielle rendue en PDF par le serveur.
    pub async fn voyage_liste_officielle_pdf(&self, id: Uuid) -> Result<DocumentDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/liste-officielle/pdf"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /voyages-messages/lus` : « tout marquer comme lu » pour les messages de séjour.
    pub async fn voyages_messages_marquer_lus(&self) -> Result<MessagesLusDto, ApiError> {
        self.appel(Methode::Post, "/voyages-messages/lus", Some(json!({})))
            .await
    }
}
