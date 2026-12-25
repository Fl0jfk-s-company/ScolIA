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

/// Invité reconnu : **prénom et nom** exacts (accents et casse ignorés). La date de naissance ne sert qu'à départager
/// des homonymes : elle ne permet pas de se faire reconnaître, ni d'être devinée par essais.
/// `invites` : (identifiant, prénom, nom, naissance).
pub fn reconnaitre(
    invites: &[(Uuid, String, String, Option<NaiveDate>)],
    prenom: &str,
    nom: &str,
    naissance: Option<NaiveDate>,
) -> Option<Uuid> {
    let n = |t: &str| crate::evaluations_v6::normaliser(t).trim().to_string();
    let (prenom, nom) = (n(prenom), n(nom));
    if prenom.is_empty() || nom.is_empty() {
        return None;
    }
    let homonymes: Vec<_> = invites
        .iter()
        .filter(|i| n(&i.1) == prenom && n(&i.2) == nom)
        .collect();
    match homonymes.as_slice() {
        [] => None,
        [seul] => Some(seul.0),
        plusieurs => {
            naissance?;
            let mut meme_jour = plusieurs.iter().filter(|i| i.3 == naissance);
            let premier = meme_jour.next()?;
            meme_jour.next().is_none().then_some(premier.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prenom_et_nom_exiges_la_date_departage() {
        let jour = NaiveDate::from_ymd_opt(2010, 3, 2);
        let autre = NaiveDate::from_ymd_opt(2011, 4, 5);
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let liste = vec![
            (a, "Zoé".to_string(), "Le Goff".to_string(), jour),
            (b, "Léo".to_string(), "Le Goff".to_string(), jour),
            (c, "Léo".to_string(), "Le Goff".to_string(), autre),
        ];
        assert_eq!(reconnaitre(&liste, "ZOE", "le-goff", None), Some(a));
        // La date seule, avec un prénom ou un nom, ne suffit jamais.
        assert_eq!(reconnaitre(&liste, "Zoe", "faux", jour), None);
        assert_eq!(reconnaitre(&liste, "", "Le Goff", jour), None);
        // Homonymes : la date les départage, sans elle on ne choisit pas.
        assert_eq!(reconnaitre(&liste, "Léo", "Le Goff", autre), Some(c));
        assert_eq!(reconnaitre(&liste, "Léo", "Le Goff", None), None);
    }
}
