//! Invitations à un événement : routes publiques (sans session) et écrans de l'équipe.

use ent_types::accueil_public::AccuseDto;
use ent_types::invitations::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, ClientAccueilPublic, Methode, PREFIXE_RELAIS};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Le nom d'adresse d'un événement n'est fait que de lettres, de chiffres et de tirets.
fn propre(slug: &str) -> String {
    slug.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

pub fn adresse_export_invitation(id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/invitations-evenements/{id}/export.csv")
}

impl ClientAccueilPublic {
    pub async fn invitation(&self, slug: &str) -> Result<InvPubliqueDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/invitation-evenement/{}", propre(slug)),
            None,
        )
        .await
    }

    pub async fn repondre_invitation(
        &self,
        slug: &str,
        b: &InvRepondreBody,
    ) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/invitation-evenement/{}/reponses", propre(slug)),
            Some(corps(b)?),
        )
        .await
    }
}

impl ClientAccueilPublic {
    pub async fn lien_invitation(&self, slug: &str, jeton: String) -> Result<InvLienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/invitation-evenement/{}/lien/consulter", propre(slug)),
            Some(corps(&InvJetonBody { jeton })?),
        )
        .await
    }

    pub async fn renvoyer_lien_invitation(
        &self,
        slug: &str,
        email: String,
    ) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/invitation-evenement/{}/lien/renvoyer", propre(slug)),
            Some(corps(&InvRenvoiBody { email })?),
        )
        .await
    }
}

impl ApiClient {
    pub async fn envoyer_liens_invitation(&self, id: Uuid) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/invitations-evenements/{id}/liens"),
            None,
        )
        .await
    }

    pub async fn creer_lien_invite(&self, invite: Uuid) -> Result<InvLienCreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/invitations-evenements/invites/{invite}/lien"),
            None,
        )
        .await
    }

    pub async fn annuler_lien_invite(&self, invite: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/invitations-evenements/invites/{invite}/lien"),
            None,
        )
        .await
    }

    pub async fn invitations(&self) -> Result<Vec<InvEvenementDto>, ApiError> {
        self.appel(Methode::Get, "/invitations-evenements", None)
            .await
    }

    pub async fn invitation_detail(&self, id: Uuid) -> Result<InvDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/invitations-evenements/{id}"), None)
            .await
    }

    pub async fn creer_invitation(&self, b: &InvEvenementBody) -> Result<InvCreeDto, ApiError> {
        self.appel(Methode::Post, "/invitations-evenements", Some(corps(b)?))
            .await
    }

    pub async fn modifier_invitation(
        &self,
        id: Uuid,
        b: &InvEvenementBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/invitations-evenements/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn supprimer_invitation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/invitations-evenements/{id}"),
            None,
        )
        .await
    }

    /// `statut` : `brouillon`, `publie` ou `clos`.
    pub async fn statut_invitation(&self, id: Uuid, statut: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/invitations-evenements/{id}/statut"),
            Some(corps(&InvStatutBody {
                statut: statut.into(),
            })?),
        )
        .await
    }

    pub async fn ajouter_invites(
        &self,
        id: Uuid,
        b: &InvInvitesAjoutBody,
    ) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/invitations-evenements/{id}/invites"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn retirer_invite(&self, invite: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/invitations-evenements/invites/{invite}"),
            None,
        )
        .await
    }

    pub async fn saisir_reponse_invitation(
        &self,
        id: Uuid,
        b: &InvSaisieBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/invitations-evenements/{id}/reponses"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn supprimer_reponse_invitation(&self, reponse: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/invitations-evenements/reponses/{reponse}"),
            None,
        )
        .await
    }
}
