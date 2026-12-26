//! Contacts d'urgence des participants d'une sortie : `POST /sante/sorties/{id}/contacts-urgence`. Le serveur
//! décide qui y a droit et journalise l'accès avant de répondre ; aucune donnée de santé n'est envoyée.

use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Deserialize)]
pub struct JoignableDto {
    pub nom: String,
    pub relation: String,
    pub telephone: Option<String>,
    pub telephone_2: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ContactsEleveDto {
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub joignables: Vec<JoignableDto>,
    /// « Ne remettre l'élève à personne sans la direction » (interdiction sans personne identifiée).
    pub consigne_direction: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ContactsSortieDto {
    pub fiches: Vec<ContactsEleveDto>,
}

impl ApiClient {
    pub async fn voyage_contacts_urgence(&self, id: Uuid) -> Result<ContactsSortieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/sorties/{id}/contacts-urgence"),
            None,
        )
        .await
    }
}
