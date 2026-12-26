//! Règles d'affichage de la page des anniversaires, sans DOM ni horloge.

use chrono::{Datelike, Duration, NaiveDate};
use ent_types::anniversaires::FetesJourDto;

/// Lundi de la semaine de `d`, décalé de `semaines` semaines.
pub fn lundi(d: NaiveDate, semaines: i32) -> NaiveDate {
    d - Duration::days(i64::from(d.weekday().num_days_from_monday()))
        + Duration::weeks(i64::from(semaines))
}

/// Jours qui ont au moins une personne à fêter.
pub fn jours_utiles(jours: Vec<FetesJourDto>) -> Vec<FetesJourDto> {
    jours
        .into_iter()
        .filter(|j| !j.eleves.is_empty() || !j.personnels.is_empty())
        .collect()
}

/// « 05/03 ».
pub fn jour_mois(jour: u32, mois: u32) -> String {
    format!("{jour:02}/{mois:02}")
}

/// Saisie « JJ/MM » ou « JJ-MM » ; la validité du couple est revérifiée par le serveur.
pub fn lire_saisie(s: &str) -> Option<(u32, u32)> {
    let (j, m) = s.trim().split_once(['/', '-'])?;
    let (j, m) = (j.trim().parse().ok()?, m.trim().parse().ok()?);
    // 2000 est bissextile : le 29 février est accepté.
    NaiveDate::from_ymd_opt(2000, m, j).map(|_| (j, m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semaine_et_saisie() {
        let jeudi = NaiveDate::from_ymd_opt(2026, 3, 5).unwrap();
        assert_eq!(
            lundi(jeudi, 0),
            NaiveDate::from_ymd_opt(2026, 3, 2).unwrap()
        );
        assert_eq!(
            lundi(jeudi, -1),
            NaiveDate::from_ymd_opt(2026, 2, 23).unwrap()
        );
        assert_eq!(lire_saisie(" 29/02 "), Some((29, 2)));
        assert_eq!(lire_saisie("5-3"), Some((5, 3)));
        assert_eq!(lire_saisie("31/04"), None);
        assert_eq!(lire_saisie("0503"), None);
        assert_eq!(jour_mois(5, 3), "05/03");
    }

    #[test]
    fn les_jours_vides_sont_ecartes() {
        let vide = FetesJourDto {
            date: NaiveDate::from_ymd_opt(2026, 3, 2).unwrap(),
            eleves: vec![],
            personnels: vec![],
        };
        assert!(jours_utiles(vec![vide]).is_empty());
    }
}
