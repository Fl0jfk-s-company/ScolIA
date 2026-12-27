//! Logique d'écran pure du recrutement RH (socle 49, RH2c) : libellés et phrases. Le serveur reste l'autorité.

use chrono::NaiveDate;

pub fn libelle_type_contrat(code: &str) -> &'static str {
    match code {
        "cdi" => "CDI",
        "cdd" => "CDD",
        "alternance" => "Alternance",
        "vacation" => "Vacation",
        _ => "Autre contrat",
    }
}

pub const TYPES_TITRE: [&str; 6] = [
    "carte_sejour",
    "carte_resident",
    "recepisse",
    "autorisation_travail",
    "visa_long_sejour",
    "autre",
];

pub fn libelle_titre(code: &str) -> &'static str {
    match code {
        "carte_sejour" => "Carte de séjour",
        "carte_resident" => "Carte de résident",
        "recepisse" => "Récépissé",
        "autorisation_travail" => "Autorisation de travail",
        "visa_long_sejour" => "Visa de long séjour",
        _ => "Autre titre",
    }
}

pub fn libelle_palier(code: &str) -> &'static str {
    match code {
        "echu" => "Échu",
        "j30" => "Expire sous 30 jours",
        _ => "Expire sous 90 jours",
    }
}

/// Quotité en points de base (10 000 = temps plein) : « 80 % ».
pub fn phrase_quotite(bps: i32) -> String {
    if bps % 100 == 0 {
        format!("{} %", bps / 100)
    } else {
        format!("{},{:02} %", bps / 100, (bps % 100).abs())
    }
}

pub fn phrase_poste(ouvert: NaiveDate, ferme: Option<NaiveDate>) -> String {
    match ferme {
        Some(f) => format!("Fermé le {}", f.format("%d/%m/%Y")),
        None => format!("Ouvert depuis le {}", ouvert.format("%d/%m/%Y")),
    }
}

pub fn phrase_sortie(sortie: Option<NaiveDate>) -> String {
    match sortie {
        Some(d) => format!("Sorti le {}", d.format("%d/%m/%Y")),
        None => "En poste".to_string(),
    }
}

/// Quotité saisie en pourcentage entier (1 à 100) vers des points de base.
pub fn quotite_depuis_pourcentage(saisie: &str) -> Option<i32> {
    let p: i32 = saisie.trim().parse().ok()?;
    (1..=100).contains(&p).then_some(p * 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotites() {
        assert_eq!(phrase_quotite(10_000), "100 %");
        assert_eq!(phrase_quotite(8_050), "80,50 %");
        assert_eq!(quotite_depuis_pourcentage(" 80 "), Some(8_000));
        assert_eq!(quotite_depuis_pourcentage("0"), None);
        assert_eq!(quotite_depuis_pourcentage("101"), None);
        assert_eq!(quotite_depuis_pourcentage("x"), None);
    }

    #[test]
    fn phrases() {
        let d = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        assert_eq!(phrase_poste(d, None), "Ouvert depuis le 01/09/2026");
        assert!(phrase_poste(d, Some(d)).starts_with("Fermé le"));
        assert_eq!(phrase_sortie(None), "En poste");
        assert_eq!(libelle_type_contrat("cdd"), "CDD");
        assert_eq!(libelle_type_contrat("zz"), "Autre contrat");
    }
}
