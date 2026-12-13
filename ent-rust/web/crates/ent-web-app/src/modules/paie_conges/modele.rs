//! Fonctions pures de la page des arrêts et congés payés : saisies, libellés, phrases.

use chrono::NaiveDate;
use ent_types::paie_rh13b::IndemniteCongesDto;

/// « AAAA-MM-JJ » → date, ou rien.
pub fn lire_date(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

/// Jours saisis avec au plus deux décimales (« 2,5 » → 2500 millièmes), strictement positifs et au plus 100.
pub fn jours_en_milli(texte: &str) -> Option<i64> {
    crate::modules::paie_variables::modele::montant_en_centimes(texte)
        .filter(|c| *c <= 10_000)
        .map(|c| c * 10)
}

/// « 45 » ou « 45,5 » (pourcentage) → millionièmes (45 % = 450 000), de 0 à 100 %.
pub fn pourcent_en_pm(texte: &str) -> Option<i64> {
    let t = texte.trim().replace(',', ".");
    if t == "0" {
        return Some(0);
    }
    crate::modules::paie_variables::modele::montant_en_centimes(&t)
        .filter(|c| *c <= 10_000)
        .map(|c| c * 100)
}

pub fn phrase_jours(milli: i64) -> String {
    format!("{},{:03} j", milli / 1000, milli % 1000)
        .replace(",000", "")
        .replace(",500 j", ",5 j")
}

pub fn libelle_base(code: &str) -> &'static str {
    match code {
        "maintien" => "maintien de salaire",
        "dixieme" => "dixième de la rémunération",
        _ => "base inconnue",
    }
}

pub fn phrase_indemnite(i: &IndemniteCongesDto, euros: fn(i64) -> String) -> String {
    format!(
        "{} retenus ({}) : maintien {}, dixième {}.",
        euros(i.retenu_centimes),
        libelle_base(&i.base_retenue),
        euros(i.maintien_centimes),
        euros(i.dixieme_centimes)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisies() {
        assert!(lire_date("2026-12-01").is_some());
        assert!(lire_date("01/12/2026").is_none());
        assert_eq!(jours_en_milli("2,5"), Some(2500));
        assert_eq!(jours_en_milli("0"), None);
        assert_eq!(jours_en_milli("101"), None);
        assert_eq!(pourcent_en_pm("45"), Some(450_000));
        assert_eq!(pourcent_en_pm("0"), Some(0));
        assert_eq!(pourcent_en_pm("101"), None);
        assert_eq!(pourcent_en_pm("abc"), None);
    }

    #[test]
    fn libelles() {
        assert_eq!(libelle_base("dixieme"), "dixième de la rémunération");
        assert_eq!(libelle_base("x"), "base inconnue");
        assert_eq!(phrase_jours(5000), "5 j");
        assert_eq!(phrase_jours(2500), "2,5 j");
        assert_eq!(phrase_jours(2250), "2,250 j");
    }
}
