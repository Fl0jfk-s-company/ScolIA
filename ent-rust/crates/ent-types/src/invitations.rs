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
    /// Classes d'élèves actifs, pour remplir la liste.
    pub classes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvPersonneBody {
    pub prenom: String,
    pub nom: String,
    #[serde(default)]
    pub naissance: Option<NaiveDate>,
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
    pub prenom: String,
    pub nom: String,
    #[serde(default)]
    pub naissance: Option<NaiveDate>,
    pub email: String,
    pub presence: bool,
    pub personnes: i32,
    /// Champ piège : rempli seulement par un robot.
    #[serde(default)]
    pub site_web: String,
}

/// Invité reconnu : au moins deux critères sur trois (prénom, nom, date de naissance), et un seul candidat au
/// meilleur score. `invites` : (identifiant, prénom, nom, naissance).
pub fn reconnaitre(
    invites: &[(Uuid, String, String, Option<NaiveDate>)],
    prenom: &str,
    nom: &str,
    naissance: Option<NaiveDate>,
) -> Option<Uuid> {
    let n = |t: &str| crate::evaluations_v6::normaliser(t).trim().to_string();
    let (prenom, nom) = (n(prenom), n(nom));
    let score = |i: &(Uuid, String, String, Option<NaiveDate>)| {
        u8::from(!prenom.is_empty() && n(&i.1) == prenom)
            + u8::from(!nom.is_empty() && n(&i.2) == nom)
            + u8::from(naissance.is_some() && i.3 == naissance)
    };
    let meilleur = invites.iter().map(score).max().filter(|s| *s >= 2)?;
    let mut candidats = invites.iter().filter(|i| score(i) == meilleur);
    let premier = candidats.next()?;
    candidats.next().is_none().then_some(premier.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deux_criteres_sur_trois_et_jamais_en_cas_de_doute() {
        let jour = NaiveDate::from_ymd_opt(2010, 3, 2);
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let liste = vec![
            (a, "Zoé".to_string(), "Le Goff".to_string(), jour),
            (b, "Léo".to_string(), "Le Goff".to_string(), jour),
        ];
        assert_eq!(reconnaitre(&liste, "ZOE", "le-goff", None), Some(a));
        assert_eq!(reconnaitre(&liste, "Zoe", "faux", jour), Some(a));
        // Nom et naissance communs aux jumeaux : ambigu.
        assert_eq!(reconnaitre(&liste, "", "Le Goff", jour), None);
        assert_eq!(reconnaitre(&liste, "Zoé", "", None), None);
    }
}
