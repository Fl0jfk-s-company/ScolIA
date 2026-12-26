//! Libellés et lecture de saisies de la prévention (testés hors navigateur). Le serveur reste juge de toute règle.

use chrono::NaiveDate;

pub const NATURES: [(&str, &str); 2] = [
    ("vss", "Questionnaire sur les violences (sur papier)"),
    ("harcelement", "Grille sur le harcèlement"),
];

pub const QUALITES: [(&str, &str); 3] = [
    ("enseignant", "Enseignant"),
    ("formee", "Personne formée au recueil de la parole"),
    ("examinateur", "Personne chargée d'examiner les réponses"),
];

pub const SUITES: [(&str, &str); 4] = [
    ("aucune", "Aucune suite"),
    ("accompagnement", "Accompagnement"),
    ("information_preoccupante", "Information préoccupante"),
    ("signalement_procureur", "Signalement au procureur"),
];

pub const CATEGORIES: [(&str, &str); 7] = [
    ("violence_physique", "Violence physique"),
    ("violence_sexuelle", "Violence sexuelle ou sexiste"),
    ("harcelement", "Harcèlement"),
    ("mise_en_danger", "Mise en danger"),
    ("deces_suicide", "Décès, suicide ou tentative"),
    ("securite_intrusion", "Sécurité, intrusion"),
    ("autre", "Autre fait grave"),
];

pub const ETATS_SEANCE: [(&str, &str); 3] = [
    ("faite", "Faite"),
    ("reportee", "Reportée"),
    ("annulee", "Annulée"),
];

pub fn libelle(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| l.to_string())
}

pub fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn libelle_etat(etat: &str) -> String {
    match etat {
        "prevue" => "Prévue".to_string(),
        autre => libelle(&ETATS_SEANCE, autre),
    }
}

pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Année scolaire affichée à partir de l'année de rentrée.
pub fn annee_scolaire(rentree: i16) -> String {
    format!("{rentree}-{}", i32::from(rentree) + 1)
}

/// Date obligatoire saisie JJ/MM/AAAA.
pub fn date_requise(saisie: &str, champ: &str) -> Result<NaiveDate, String> {
    match crate::modules::attestations::modele::analyser_date(saisie)? {
        Some(d) => Ok(d),
        None => Err(format!("Indiquez {champ} (JJ/MM/AAAA).")),
    }
}

/// Nombre entier positif ou nul saisi.
pub fn nombre(saisie: &str, champ: &str) -> Result<i32, String> {
    saisie
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|n| *n >= 0)
        .ok_or_else(|| format!("Indiquez {champ} (un nombre)."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisies() {
        assert_eq!(annee_scolaire(2026), "2026-2027");
        assert!(date_requise("", "la date").is_err());
        assert_eq!(
            date_requise("12/03/2027", "la date").map(date_fr),
            Ok("12/03/2027".into())
        );
        assert_eq!(nombre(" 24 ", "le nombre"), Ok(24));
        assert!(nombre("-1", "le nombre").is_err());
        assert_eq!(libelle_etat("prevue"), "Prévue");
        assert_eq!(libelle_etat("faite"), "Faite");
    }
}
