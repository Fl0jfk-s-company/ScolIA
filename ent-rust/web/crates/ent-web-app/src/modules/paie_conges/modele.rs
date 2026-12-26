//! Fonctions pures de la page des arrêts et congés payés : saisies, libellés, phrases.

use chrono::NaiveDate;
use ent_types::paie_rh13b::IndemniteCongesDto;
use ent_types::paie_rh13e::RegularisationDto;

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

/// Heures en centièmes : 160 050 → « 1 600,50 h ».
pub fn phrase_heures_centiemes(c: i64) -> String {
    format!("{},{:02} h", c / 100, c % 100)
}

pub fn phrase_regularisation(r: &RegularisationDto, euros: fn(i64) -> String) -> String {
    let base = format!(
        "{} effectuées pour {} dues",
        phrase_heures_centiemes(r.heures_effectuees_centiemes),
        phrase_heures_centiemes(r.heures_dues_centiemes)
    );
    match r.sens.as_str() {
        "a_payer" => format!(
            "{base} : {} en plus à payer majorées, soit {} (proposition, rien n'est appliqué au bulletin).",
            phrase_heures_centiemes(r.ecart_centiemes),
            euros(r.montant_centimes)
        ),
        "manque" => format!(
            "{base} : {} en moins, constat sans retenue automatique.",
            phrase_heures_centiemes(r.ecart_centiemes)
        ),
        _ => format!("{base} : rien à régulariser."),
    }
}

/// Jours fériés qu'un employeur peut déclarer travaillés (code du serveur, libellé).
pub const FERIES_TRAVAILLABLES: &[(&str, &str)] = &[
    ("jour_an", "Jour de l'an"),
    ("lundi_paques", "Lundi de Pâques"),
    ("fete_travail", "1er mai"),
    ("victoire_1945", "8 mai"),
    ("ascension", "Ascension"),
    ("lundi_pentecote", "Lundi de Pentecôte"),
    ("fete_nationale", "14 juillet"),
    ("assomption", "15 août"),
    ("toussaint", "1er novembre"),
    ("armistice_1918", "11 novembre"),
    ("noel", "25 décembre"),
    ("vendredi_saint", "Vendredi saint (Alsace-Moselle)"),
    ("saint_etienne", "26 décembre (Alsace-Moselle)"),
];

/// Limite du décompte, à dire là où un congé se saisit.
pub const AVIS_TEMPS_PARTIEL: &str = "Temps partiel non géré par le décompte des congés : l'ENT ne connaît pas les jours \
     travaillés. Comme premier jour d'absence, saisissez le premier jour qui aurait dû être travaillé, et faites vérifier \
     le nombre de jours décomptés par la paie.";

/// La phrase qui dit l'effet du mode de décompte.
pub fn phrase_decompte(mode: &str) -> &'static str {
    if mode == "ouvres" {
        "Jours ouvrés : 25 jours par an (5 par semaine), du lundi au vendredi, fériés chômés non décomptés."
    } else {
        "Jours ouvrables : 30 jours par an (6 par semaine), du premier jour d'absence à la veille de la reprise, samedi \
         compris, fériés chômés non décomptés."
    }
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
    fn heures() {
        assert_eq!(phrase_heures_centiemes(160_050), "1600,50 h");
        assert_eq!(phrase_heures_centiemes(5), "0,05 h");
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
