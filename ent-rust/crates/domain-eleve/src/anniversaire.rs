//! Anniversaires : règles de dates pures, sans horloge ni base. Aucune année de naissance n'entre dans ces calculs.

use chrono::{Datelike, Duration, NaiveDate};

fn bissextile(annee: i32) -> bool {
    NaiveDate::from_ymd_opt(annee, 2, 29).is_some()
}

/// Les (mois, jour) de naissance fêtés à cette date : le 28 février d'une année non bissextile fête aussi le 29.
pub fn jours_fetes(date: NaiveDate) -> Vec<(u32, u32)> {
    let mut v = vec![(date.month(), date.day())];
    if date.month() == 2 && date.day() == 28 && !bissextile(date.year()) {
        v.push((2, 29));
    }
    v
}

/// Sept jours à partir de `debut`.
pub fn semaine(debut: NaiveDate) -> [NaiveDate; 7] {
    std::array::from_fn(|i| debut + Duration::days(i as i64))
}

/// Couple (jour, mois) possible dans au moins une année (le 29/02 est admis).
pub fn jour_mois_valide(jour: u32, mois: u32) -> bool {
    NaiveDate::from_ymd_opt(2000, mois, jour).is_some()
}

/// « JJ/MM » ou « JJ/MM/AAAA » (séparateurs `/`, `-`, `.`) ; « AAAA-MM-JJ » aussi. **L'année est jetée.**
pub fn lire_jour_mois(texte: &str) -> Option<(u32, u32)> {
    let p: Vec<&str> = texte.trim().split(['/', '-', '.']).map(str::trim).collect();
    let n = |s: &str| {
        (!s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let (jour, mois) = match p.as_slice() {
        [j, m] => (n(j)?, n(m)?),
        [a, m, j] if a.len() == 4 => (n(j)?, n(m)?),
        [j, m, a] if a.len() == 4 || a.len() == 2 => {
            n(a)?;
            (n(j)?, n(m)?)
        }
        _ => return None,
    };
    jour_mois_valide(jour, mois).then_some((jour, mois))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn le_29_fevrier_se_fete_le_28_les_annees_ordinaires() {
        assert_eq!(jours_fetes(d(2027, 2, 28)), [(2, 28), (2, 29)]);
        assert_eq!(jours_fetes(d(2028, 2, 28)), [(2, 28)]);
        assert_eq!(jours_fetes(d(2028, 2, 29)), [(2, 29)]);
        // 2100 n'est pas bissextile.
        assert_eq!(jours_fetes(d(2100, 2, 28)), [(2, 28), (2, 29)]);
        assert_eq!(jours_fetes(d(2027, 3, 1)), [(3, 1)]);
    }

    #[test]
    fn une_semaine_passe_le_nouvel_an() {
        let s = semaine(d(2026, 12, 28));
        assert_eq!(s[0], d(2026, 12, 28));
        assert_eq!(s[6], d(2027, 1, 3));
    }

    #[test]
    fn lit_un_jour_et_un_mois_sans_garder_l_annee() {
        assert_eq!(lire_jour_mois("5/3"), Some((5, 3)));
        assert_eq!(lire_jour_mois(" 29/02 "), Some((29, 2)));
        assert_eq!(lire_jour_mois("07/11/1980"), Some((7, 11)));
        assert_eq!(lire_jour_mois("1980-11-07"), Some((7, 11)));
        for faux in ["31/04", "12/13", "abc", "12", "1/2/3/4", "+1/2"] {
            assert_eq!(lire_jour_mois(faux), None, "{faux}");
        }
    }
}
