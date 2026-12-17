//! Phrases communes aux écrans RH du socle 49 (rapports, régimes, états payeurs, contrats publics, collectivité) :
//! montants, mois, effectifs masqués. Logique pure, testée en natif ; le serveur reste l'autorité.

use chrono::{Datelike, NaiveDate};

/// Texte affiché quand le serveur masque un effectif sous le seuil de diffusion (R-RH25).
pub const MASQUE: &str = "Masqué (effectif trop faible)";

/// Premier jour du mois d'une date.
pub fn premier_du_mois(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

/// Premier jour du mois précédent.
pub fn mois_precedent(d: NaiveDate) -> NaiveDate {
    let p = premier_du_mois(d);
    p.pred_opt().map(premier_du_mois).unwrap_or(p)
}

/// Premier jour du mois suivant.
pub fn mois_suivant(d: NaiveDate) -> NaiveDate {
    let p = premier_du_mois(d);
    p.checked_add_months(chrono::Months::new(1)).unwrap_or(p)
}

/// « décembre 2026 » (minuscule, comme le reste des écrans RH).
pub fn mois_en_lettres(d: NaiveDate) -> String {
    format!("{} {}", crate::noyau::temps::nom_mois(d.month()), d.year())
}

/// Montant en centimes, écrit « 1 234,50 € » (espace insécable fine avant les milliers).
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "−" } else { "" };
    let a = centimes.unsigned_abs();
    let (e, c) = (a / 100, a % 100);
    let chiffres = e.to_string();
    let mut groupes = String::new();
    for (i, ch) in chiffres.chars().enumerate() {
        if i > 0 && (chiffres.len() - i) % 3 == 0 {
            groupes.push('\u{202f}');
        }
        groupes.push(ch);
    }
    format!("{signe}{groupes},{c:02}\u{a0}€")
}

/// Un effectif : le nombre, ou la mention de masquage. Jamais de nombre quand le serveur masque.
pub fn phrase_effectif(effectif: Option<i64>, masque: bool) -> String {
    match (masque, effectif) {
        (true, _) | (false, None) => MASQUE.to_string(),
        (false, Some(1)) => "1 personne".to_string(),
        (false, Some(n)) => format!("{n} personnes"),
    }
}

/// Un montant masqué ou non.
pub fn phrase_montant(centimes: Option<i64>, masque: bool) -> String {
    match (masque, centimes) {
        (false, Some(c)) => euros(c),
        _ => MASQUE.to_string(),
    }
}

/// Date courte « 05/12/2026 ».
pub fn date_courte(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Lit une date `AAAA-MM-JJ` d'un champ `date` natif.
pub fn lire_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn mois() {
        assert_eq!(premier_du_mois(d(2026, 12, 17)), d(2026, 12, 1));
        assert_eq!(mois_precedent(d(2026, 1, 15)), d(2025, 12, 1));
        assert_eq!(mois_suivant(d(2026, 12, 15)), d(2027, 1, 1));
        assert_eq!(mois_en_lettres(d(2026, 12, 3)), "décembre 2026");
    }

    #[test]
    fn montants() {
        assert_eq!(euros(0), "0,00\u{a0}€");
        assert_eq!(euros(123_456), "1\u{202f}234,56\u{a0}€");
        assert_eq!(euros(100_000_000), "1\u{202f}000\u{202f}000,00\u{a0}€");
        assert_eq!(euros(-5), "−0,05\u{a0}€");
    }

    #[test]
    fn effectifs_masques_ne_montrent_jamais_de_nombre() {
        assert_eq!(phrase_effectif(Some(3), true), MASQUE);
        assert_eq!(phrase_effectif(None, false), MASQUE);
        assert_eq!(phrase_effectif(Some(1), false), "1 personne");
        assert_eq!(phrase_effectif(Some(12), false), "12 personnes");
        assert_eq!(phrase_montant(Some(1000), true), MASQUE);
        assert_eq!(phrase_montant(None, false), MASQUE);
        assert_eq!(phrase_montant(Some(1000), false), "10,00\u{a0}€");
    }

    #[test]
    fn dates() {
        assert_eq!(date_courte(d(2026, 2, 3)), "03/02/2026");
        assert_eq!(lire_date("2026-02-03"), Some(d(2026, 2, 3)));
        assert_eq!(lire_date("n'importe quoi"), None);
    }
}
