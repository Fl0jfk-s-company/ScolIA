//! Invitation en une fois des comptes en attente : aperçu, envoi confirmé, résultat ligne par ligne.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Ce que désigne une ligne : un compte déjà créé jamais activé, un élève ou un responsable sans compte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GenreEnAttente {
    Compte,
    EleveSansCompte,
    ResponsableSansCompte,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteEnAttenteDto {
    pub genre: GenreEnAttente,
    /// Identifiant du compte, de l'élève ou de la fiche personne du responsable, selon le genre.
    pub id: Uuid,
    pub nom: String,
    /// `parent`, `eleve`, ou le rôle du personnel.
    pub profil: String,
    pub courriel: Option<String>,
    /// Dernier lien d'activation réellement parti.
    pub dernier_envoi: Option<DateTime<Utc>>,
    pub lien_expire_le: Option<DateTime<Utc>>,
    /// `a_envoyer`, `recent` (moins de 24 h), `adresse_manquante`, `adresse_responsable`, `adresse_partagee`,
    /// `adresse_deja_utilisee`, `invitation_en_cours` ou `compte_autre_fiche`.
    pub etat: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuInvitationsDto {
    pub lignes: Vec<CompteEnAttenteDto>,
    /// La liste a été coupée : traiter puis actualiser.
    pub tronquee: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvoiInvitationsDto {
    #[serde(default)]
    pub comptes: Vec<Uuid>,
    #[serde(default)]
    pub eleves: Vec<Uuid>,
    #[serde(default)]
    pub responsables: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatInvitationDto {
    pub id: Uuid,
    /// `envoyee`, `recente`, `deja_active`, `adresse_manquante`, `adresse_responsable`, `adresse_partagee`,
    /// `adresse_deja_utilisee`, `invitation_en_cours`, `compte_autre_fiche`,
    /// `refusee` ou `echec`.
    pub resultat: String,
}
