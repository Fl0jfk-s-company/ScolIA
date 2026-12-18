//! Invitation d'un agent, côté personne invitée (socle 6, lot P2 ; socle 11, MB3a) : routes publiques
//! `POST /invitations/personnel/consulter` et `/accepter` d'`ent-api`, inchangées. Le jeton est la preuve ;
//! toute invitation non valide reçoit la même réponse 400.

use ent_types::personnels::{InvitationAccepteeDto, InvitationApercuDto};
use serde_json::json;

use crate::{ApiClient, ApiError, Methode};

/// Ce que la personne invitée renseigne pour accepter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieAcceptation {
    /// Nouvelle identité : mot de passe choisi.
    pub mot_de_passe: Option<String>,
    /// Nouvelle identité, invitation par QR code seulement.
    pub email: Option<String>,
    pub nom_affiche: Option<String>,
    /// Identité existante : confirmation explicite du rattachement.
    pub confirmer_rattachement: bool,
}

impl ApiClient {
    /// Aperçu sans effet : ne consomme pas l'invitation.
    pub async fn consulter_invitation_personnel(
        &self,
        jeton: &str,
    ) -> Result<InvitationApercuDto, ApiError> {
        self.appel(
            Methode::Post,
            "/invitations/personnel/consulter",
            Some(json!({ "token": jeton })),
        )
        .await
    }

    /// Accepte l'invitation. Aucune session n'est ouverte : la personne se connecte ensuite.
    pub async fn accepter_invitation_personnel(
        &self,
        jeton: &str,
        saisie: &SaisieAcceptation,
    ) -> Result<InvitationAccepteeDto, ApiError> {
        let mut corps = json!({
            "token": jeton,
            "confirmer_rattachement": saisie.confirmer_rattachement,
        });
        if let Some(v) = &saisie.mot_de_passe {
            corps["mot_de_passe"] = json!(v);
        }
        if let Some(v) = &saisie.email {
            corps["email"] = json!(v);
        }
        if let Some(v) = &saisie.nom_affiche {
            corps["nom_affiche"] = json!(v);
        }
        self.appel(
            Methode::Post,
            "/invitations/personnel/accepter",
            Some(corps),
        )
        .await
    }
}
