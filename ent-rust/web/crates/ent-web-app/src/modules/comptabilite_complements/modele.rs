//! Libellés et saisies des compléments de comptabilité (aucune règle : le serveur décide).

use chrono::NaiveDate;

pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Valeur d'un champ date.
pub fn lire_date(s: &str) -> Result<NaiveDate, String> {
    s.trim().parse().map_err(|_| "Date attendue.".to_string())
}

/// Valeur d'un champ mois (`2026-03`) : le premier jour du mois, au format attendu par le serveur.
pub fn premier_du_mois(s: &str) -> Result<NaiveDate, String> {
    format!("{}-01", s.trim())
        .parse()
        .map_err(|_| "Mois attendu (par exemple 2026-03).".to_string())
}

pub fn texte_ou_rien(s: String) -> Option<String> {
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn libelle_collision(etat: &str) -> &'static str {
    match etat {
        "levee" => "Levée",
        "levee_proposee" => "Levée proposée, à confirmer par une autre personne",
        _ => "À examiner",
    }
}

pub fn libelle_critere(critere: &str) -> &'static str {
    match critere {
        "siren" => "même SIREN",
        "iban" => "même compte bancaire",
        _ => "même nom",
    }
}

pub const UNITES: [(&str, &str); 4] = [
    ("repas", "Repas"),
    ("nuitee", "Nuitées"),
    ("eleve", "Élèves"),
    ("jour", "Jours"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mois_saisi_donne_le_premier_jour() {
        assert_eq!(
            premier_du_mois("2026-03").map(date_fr),
            Ok("01/03/2026".to_string())
        );
        assert!(premier_du_mois("mars").is_err());
        assert_eq!(texte_ou_rien("  ".to_string()), None);
    }
}
