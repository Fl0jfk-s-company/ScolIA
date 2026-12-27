//! Socle 28, lot MS6 : lettre d'activation imprimée, code de confirmation et séance d'activation en classe (MSE-286, MSE-291).
//! Le code de la lettre ne suffit jamais seul : il faut aussi un code reçu sur une coordonnée de la personne, ou celui de la séance.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Lettres par impression : au-delà, l'impression suivante reprend les comptes sans lettre.
pub const LETTRES_MAX: i64 = 400;
/// Durée d'une séance en classe.
pub const SEANCE_MINUTES: i64 = 20;

pub const PUBLICS_LETTRE: [(&str, &str); 3] = [
    ("familles", "Familles"),
    ("eleves", "Élèves"),
    ("personnels", "Personnels"),
];

/// Comptes à activer d'une classe, de ce que la personne peut imprimer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseLettres {
    pub classe_id: Uuid,
    pub libelle: String,
    pub eleves: i64,
    pub familles: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LettresVue {
    pub classes: Vec<ClasseLettres>,
    /// Vide : la personne ne gère pas les comptes des personnels.
    pub personnels: Option<i64>,
}

/// Imprimer : les familles ou les élèves d'une classe, les personnels, ou un seul compte.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImprimerLettres {
    /// `familles`, `eleves` ou `personnels` ; ignoré pour un seul compte.
    #[serde(default)]
    pub public: String,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub compte_id: Option<Uuid>,
}

/// La personne recopie le code de sa lettre ; en classe, elle ajoute celui du tableau.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaisirLettre {
    pub code: String,
    #[serde(default)]
    pub seance: Option<String>,
    /// Porté par le QR ; ignoré quand l'adresse du site désigne déjà l'établissement (D-012).
    #[serde(default)]
    pub etablissement_id: Option<Uuid>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmerLettre {
    pub code: String,
    pub confirmation: String,
    #[serde(default)]
    pub etablissement_id: Option<Uuid>,
}

/// Suite donnée : un code est parti vers `envoye_a`, ou le jeton pour choisir son mot de passe tout de suite.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiteLettre {
    pub envoye_a: Option<String>,
    pub jeton: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseSeance {
    pub classe_id: Uuid,
    pub libelle: String,
    /// Élèves de la classe dont le compte reste à activer.
    pub a_activer: i64,
    pub seance: Option<SeanceEnCours>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceEnCours {
    pub id: Uuid,
    pub expire_le: DateTime<Utc>,
    /// Comptes activés pendant la séance.
    pub actives: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OuvrirSeance {
    pub classe_id: Uuid,
}

/// Le code à écrire au tableau, montré une seule fois.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceOuverte {
    pub id: Uuid,
    pub code: String,
    pub expire_le: DateTime<Utc>,
}

/// Code de lettre tel qu'on le recopie : majuscules, tirets et espaces oubliés. Pure, partagée avec l'écran.
pub fn code_lettre_propre(saisie: &str) -> Option<String> {
    let c: String = saisie
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .flat_map(char::to_uppercase)
        .take(13)
        .collect();
    (c.len() == 12 && c.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(c)
}

/// Six chiffres, espaces oubliés.
pub fn code_six_chiffres(saisie: &str) -> Option<String> {
    let c: String = saisie
        .chars()
        .filter(|c| !c.is_whitespace())
        .take(7)
        .collect();
    (c.len() == 6 && c.bytes().all(|b| b.is_ascii_digit())).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_recopie_un_code_comme_on_veut() {
        assert_eq!(
            code_lettre_propre(" abcd-efgh 2345 ").as_deref(),
            Some("ABCDEFGH2345")
        );
        assert_eq!(code_lettre_propre("ABCD-EFGH-234"), None);
        assert_eq!(code_lettre_propre("ABCD-EFGH-23456"), None);
        assert_eq!(code_lettre_propre("ABCD-EFGH-234é"), None);
        assert_eq!(code_six_chiffres("123 456").as_deref(), Some("123456"));
        assert_eq!(code_six_chiffres("1234567"), None);
        assert_eq!(code_six_chiffres("12345a"), None);
    }
}
