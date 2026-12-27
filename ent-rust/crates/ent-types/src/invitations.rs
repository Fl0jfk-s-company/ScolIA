//! Invitations à un événement : réponse sans compte et gestion par l'équipe.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvEvenementBody {
    pub titre: String,
    #[serde(default)]
    pub introduction: String,
    /// `neutre` ou `remise_diplome`.
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub lieu: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    #[serde(default)]
    pub cloture_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub places_max: Option<i32>,
    pub personnes_max: i32,
    pub liste_obligatoire: bool,
    #[serde(default)]
    pub destinataires: Vec<String>,
    pub conservation_mois: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvEvenementDto {
    pub id: Uuid,
    pub slug: String,
    /// `brouillon`, `publie` ou `clos`.
    pub statut: String,
    pub reglages: InvEvenementBody,
    pub invites: i64,
    pub oui: i64,
    pub non: i64,
    pub personnes: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvInviteDto {
    pub id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub classe: String,
    /// `None` : pas encore de réponse.
    pub presence: Option<bool>,
    /// Un lien personnel est en cours de validité.
    #[serde(default)]
    pub lien_actif: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvReponseDto {
    pub id: Uuid,
    pub invite_id: Option<Uuid>,
    pub prenom: String,
    pub nom: String,
    pub classe: String,
    pub email: String,
    pub presence: bool,
    pub personnes: i32,
    /// `web` ou `equipe`.
    pub origine: String,
    pub modifie_le: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvDetailDto {
    pub evenement: InvEvenementDto,
    pub invites: Vec<InvInviteDto>,
    pub reponses: Vec<InvReponseDto>,
    /// Invités protégés que ce compte ne peut pas voir : ni nom ni réponse.
    #[serde(default)]
    pub masques: i64,
    /// Classes d'élèves actifs, pour remplir la liste.
    pub classes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvPersonneBody {
    pub prenom: String,
    pub nom: String,
    #[serde(default)]
    pub naissance: Option<NaiveDate>,
    /// Adresse où envoyer le lien personnel.
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InvInvitesAjoutBody {
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub personnes: Vec<InvPersonneBody>,
}

/// Réponse saisie par l'équipe (téléphone, courrier).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvSaisieBody {
    #[serde(default)]
    pub invite_id: Option<Uuid>,
    #[serde(default)]
    pub prenom: String,
    #[serde(default)]
    pub nom: String,
    #[serde(default)]
    pub email: String,
    pub presence: bool,
    pub personnes: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvStatutBody {
    pub statut: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvCreeDto {
    pub id: Uuid,
}

/// Page publique : aucune donnée personnelle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvPubliqueDto {
    pub titre: String,
    pub introduction: String,
    pub theme: String,
    pub lieu: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub cloture_le: Option<DateTime<Utc>>,
    pub ouvert: bool,
    pub complet: bool,
    pub personnes_max: i32,
    pub liste_obligatoire: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvRepondreBody {
    /// Jeton du lien personnel : il désigne l'invité, `prenom` et `nom` sont alors ignorés.
    #[serde(default)]
    pub jeton: Option<String>,
    /// Réponse libre, seulement quand la liste n'est pas obligatoire.
    #[serde(default)]
    pub prenom: String,
    #[serde(default)]
    pub nom: String,
    pub email: String,
    pub presence: bool,
    pub personnes: i32,
    /// Champ piège : rempli seulement par un robot.
    #[serde(default)]
    pub site_web: String,
}

/// Lien personnel : le jeton, jamais dans un chemin d'adresse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvJetonBody {
    pub jeton: String,
}

/// Demande de renvoi du lien à l'adresse connue de l'établissement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvRenvoiBody {
    pub email: String,
}

/// Ce que voit le porteur d'un lien personnel : son nom et sa réponse, rien d'autre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvLienDto {
    pub prenom: String,
    pub nom: String,
    pub presence: Option<bool>,
    pub personnes: i32,
    pub email: String,
}

/// Lien à remettre à la main (invité sans adresse). Il remplace le précédent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvLienCreeDto {
    pub lien: String,
}

/// Comparaison des noms saisis à la liste des invités (masquage des élèves protégés seulement).
pub fn meme_nom(a: (&str, &str), b: (&str, &str)) -> bool {
    let n = |t: &str| crate::evaluations_v6::normaliser(t).trim().to_string();
    n(a.0) == n(b.0) && n(a.1) == n(b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meme_nom_ignore_accents_casse_et_tirets() {
        assert!(meme_nom(("Zoé", "Le Goff"), ("ZOE", "le-goff")));
        assert!(!meme_nom(("Zoé", "Le Goff"), ("Zoé", "Autre")));
    }
}
