//! Logique pure de l'écran des réunions : libellés, listes proposées et saisies de date et d'heure.

use chrono::{NaiveDate, NaiveTime};

fn paires(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, v)| (c.to_string(), v.to_string()))
        .collect()
}

pub fn options_natures() -> Vec<(String, String)> {
    paires(&[
        ("ess", "Équipe de suivi de la scolarisation"),
        ("equipe_educative", "Équipe éducative"),
        ("suivi", "Réunion de suivi"),
        ("bilan", "Bilan"),
    ])
}

pub fn libelle_nature(n: &str) -> &'static str {
    match n {
        "ess" => "Équipe de suivi (ESS)",
        "equipe_educative" => "Équipe éducative",
        "suivi" => "Réunion de suivi",
        "bilan" => "Bilan",
        _ => "Réunion",
    }
}

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "planifiee" => "Planifiée",
        "tenue" => "Tenue",
        "annulee" => "Annulée",
        _ => "—",
    }
}

/// Qualités du personnel et des intervenants (famille et élève passent par leur compte).
pub fn options_qualites_personnel() -> Vec<(String, String)> {
    paires(&[
        ("professeur", "Professeur"),
        ("aesh", "Accompagnant (AESH)"),
        ("cpe", "CPE"),
        ("infirmiere", "Infirmière"),
        ("psychologue", "Psychologue"),
        ("direction", "Direction"),
        ("enseignant_referent", "Enseignant référent"),
        ("autre", "Autre"),
    ])
}

pub fn libelle_qualite(q: &str) -> &'static str {
    match q {
        "famille" => "Responsable légal",
        "eleve" => "Élève",
        "enseignant_referent" => "Enseignant référent",
        "professeur" => "Professeur",
        "aesh" => "AESH",
        "cpe" => "CPE",
        "infirmiere" => "Infirmière",
        "psychologue" => "Psychologue",
        "direction" => "Direction",
        _ => "Intervenant",
    }
}

pub fn options_motifs_annulation() -> Vec<(String, String)> {
    paires(&[
        ("indisponibilite", "Indisponibilité"),
        ("famille_absente", "Famille absente"),
        ("sans_objet", "Sans objet"),
        ("autre", "Autre"),
    ])
}

pub fn options_decisions() -> Vec<(String, String)> {
    paires(&[
        ("mesure_ajoutee", "Mesure ajoutée"),
        ("mesure_retiree", "Mesure retirée"),
        ("demande_mdph", "Demande à la MDPH"),
        ("orientation", "Orientation"),
        ("autre", "Autre décision"),
    ])
}

pub fn libelle_decision(d: &str) -> &'static str {
    match d {
        "mesure_ajoutee" => "Mesure ajoutée",
        "mesure_retiree" => "Mesure retirée",
        "demande_mdph" => "Demande à la MDPH",
        "orientation" => "Orientation",
        _ => "Autre décision",
    }
}

pub fn date_requise(s: &str) -> Result<NaiveDate, &'static str> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| "Choisissez un jour.")
}

pub fn date_facultative(s: &str) -> Result<Option<NaiveDate>, &'static str> {
    if s.trim().is_empty() {
        Ok(None)
    } else {
        date_requise(s).map(Some)
    }
}

pub fn heure_facultative(s: &str) -> Result<Option<NaiveTime>, &'static str> {
    if s.trim().is_empty() {
        return Ok(None);
    }
    NaiveTime::parse_from_str(s.trim(), "%H:%M")
        .map(Some)
        .map_err(|_| "Heure attendue (08:30).")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_saisies_facultatives_acceptent_le_vide() {
        assert_eq!(date_facultative(""), Ok(None));
        assert_eq!(heure_facultative(" "), Ok(None));
        assert!(heure_facultative("25:00").is_err());
        assert!(date_requise("").is_err());
        assert!(date_requise("2027-01-12").is_ok());
    }
}
