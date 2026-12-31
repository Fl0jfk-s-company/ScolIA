//! Calendrier des absences (ABP-173) et présence d'un agent (ABP-155) : calculs purs, testés.

use chrono::{Datelike, Duration, NaiveDate};
use ent_types::absences_personnels::AbsenceOrganisationDto;

use crate::noyau::temps::a_paris;

/// Lundi de la semaine qui contient `jour`.
pub fn lundi_de(jour: NaiveDate) -> NaiveDate {
    jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()))
}

/// L'absence couvre-t-elle ce jour, en heure de Paris ? La fin est exclusive (minuit ne compte pas).
pub fn couvre(a: &AbsenceOrganisationDto, jour: NaiveDate) -> bool {
    let du = a_paris(a.debut).date();
    let au = a_paris(a.fin - Duration::seconds(1)).date();
    du <= jour && jour <= au
}

/// Les noms à afficher pour un jour, triés et sans doublon ; « à confirmer » pour une absence seulement signalée.
pub fn absents_du(liste: &[AbsenceOrganisationDto], jour: NaiveDate) -> Vec<String> {
    let mut noms: Vec<String> = liste
        .iter()
        .filter(|a| couvre(a, jour))
        .map(|a| {
            let nom = a
                .agent_label
                .clone()
                .unwrap_or_else(|| "Un agent".to_string());
            if a.confirmee {
                nom
            } else {
                format!("{nom} (à confirmer)")
            }
        })
        .collect();
    noms.sort();
    noms.dedup();
    noms
}

pub fn libelle_presence(statut: &str) -> &'static str {
    match statut {
        "oui" => "Présent",
        "non" => "Absent",
        _ => "Inconnu : une absence est signalée mais pas confirmée, ou rien ne permet de le dire",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    fn j(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, m, d).unwrap()
    }

    #[test]
    fn une_absence_couvre_ses_jours_de_paris_et_pas_minuit_suivant() {
        // Du lundi 4 à 0 h (Paris) au mercredi 6 à 0 h : lundi et mardi.
        let a = AbsenceOrganisationDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            agent_label: Some("Severus Rogue".into()),
            debut: Utc.with_ymd_and_hms(2027, 1, 3, 23, 0, 0).unwrap(),
            fin: Utc.with_ymd_and_hms(2027, 1, 5, 23, 0, 0).unwrap(),
            confirmee: false,
        };
        assert!(!couvre(&a, j(1, 3)));
        assert!(couvre(&a, j(1, 4)) && couvre(&a, j(1, 5)));
        assert!(!couvre(&a, j(1, 6)));
        assert_eq!(
            absents_du(std::slice::from_ref(&a), j(1, 4)),
            vec!["Severus Rogue (à confirmer)"]
        );
        assert_eq!(lundi_de(j(1, 10)), j(1, 4));
    }
}
