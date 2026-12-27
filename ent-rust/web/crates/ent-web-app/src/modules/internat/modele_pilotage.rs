//! Logique d'écran pure des pages de plan, d'encadrement, de bilans, d'installation, de nuits du mois et de registre
//! (socle 41, lots I1, I6, I7a, I8, I9a, I12). Aucune règle métier : le serveur décide.

use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use ent_types::internat::{JoursRythmeDto, PlanChambreDto};
use ent_types::internat_rentree::{CreneauRefDto, InstallationJourDto};

pub const JOURS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];

pub const MOTIFS_AFFECTATION: [(&str, &str); 6] = [
    ("rentree", "Rentrée"),
    ("demande_eleve", "Demande de l'élève"),
    ("conflit", "Conflit de cohabitation"),
    ("travaux", "Travaux"),
    ("relogement", "Relogement"),
    ("autre", "Autre"),
];

pub const FONCTIONS_NUIT: [(&str, &str); 4] = [
    ("aed", "Assistant d'éducation"),
    ("maitre_internat", "Maître d'internat"),
    ("cpe_loge", "CPE logé"),
    ("veilleur", "Veilleur"),
];

pub fn date_saisie(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok()
}

pub fn heure_saisie(t: &str) -> Option<NaiveTime> {
    let t = t.trim();
    NaiveTime::parse_from_str(t, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M:%S"))
        .ok()
}

pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn lundi_de(d: NaiveDate) -> NaiveDate {
    d - Duration::days(i64::from(d.weekday().num_days_from_monday()))
}

pub fn premier_du_mois(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

/// Les sept cases (lundi … dimanche) vers le rythme du contrat.
pub fn rythme(cases: [bool; 7]) -> JoursRythmeDto {
    JoursRythmeDto {
        lundi: cases[0],
        mardi: cases[1],
        mercredi: cases[2],
        jeudi: cases[3],
        vendredi: cases[4],
        samedi: cases[5],
        dimanche: cases[6],
    }
}

pub fn resume_rythme(r: &JoursRythmeDto) -> String {
    let v = [
        r.lundi, r.mardi, r.mercredi, r.jeudi, r.vendredi, r.samedi, r.dimanche,
    ];
    let l: Vec<&str> = JOURS
        .iter()
        .zip(v)
        .filter(|(_, b)| *b)
        .map(|(j, _)| *j)
        .collect();
    if l.is_empty() {
        "Aucun soir".to_string()
    } else {
        l.join(", ")
    }
}

/// « 3 libres, 1 neutralisé » ; le plan ne porte aucun nom (R-IT32).
pub fn resume_chambre(c: &PlanChambreDto) -> String {
    let n = |etat: &str| c.lits.iter().filter(|l| l.etat == etat).count();
    let mut t = format!(
        "{} occupé(s), {} libre(s)",
        n("occupe") + c.occupants_sans_lit.len(),
        n("libre")
    );
    if n("neutralise") > 0 {
        t.push_str(&format!(", {} neutralisé(s)", n("neutralise")));
    }
    if c.surcapacite {
        t.push_str(", surcapacité");
    }
    t
}

/// Jours d'installation saisis, une ligne par jour : « 2027-08-30 09:00 17:00 ». `None` si une ligne est illisible.
pub fn jours_installation(texte: &str) -> Option<Vec<InstallationJourDto>> {
    texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut p = l.split_whitespace();
            let (j, o, f) = (p.next()?, p.next()?, p.next()?);
            if p.next().is_some() {
                return None;
            }
            Some(InstallationJourDto {
                jour: date_saisie(j)?,
                ouverture: heure_saisie(o)?,
                fermeture: heure_saisie(f)?,
            })
        })
        .collect()
}

/// Créneaux fermés, une ligne par créneau : « 2027-08-30 12:00 ».
pub fn creneaux_fermes(texte: &str) -> Option<Vec<CreneauRefDto>> {
    texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut p = l.split_whitespace();
            let (j, h) = (p.next()?, p.next()?);
            if p.next().is_some() {
                return None;
            }
            Some(CreneauRefDto {
                jour: date_saisie(j)?,
                debut: heure_saisie(h)?,
            })
        })
        .collect()
}

pub fn texte_jours(jours: &[InstallationJourDto]) -> String {
    jours
        .iter()
        .map(|j| {
            format!(
                "{} {} {}",
                j.jour,
                j.ouverture.format("%H:%M"),
                j.fermeture.format("%H:%M")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn texte_fermes(f: &[CreneauRefDto]) -> String {
    f.iter()
        .map(|c| format!("{} {}", c.jour, c.debut.format("%H:%M")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Taux d'occupation en pour cent, `None` sans lit.
pub fn taux_occupation(occupes: i64, lits: i64) -> Option<i64> {
    (lits > 0).then(|| (occupes * 100 + lits / 2) / lits)
}

/// Nom lisible d'une catégorie de purge.
pub fn libelle_categorie_purge(code: &str) -> &'static str {
    match code {
        "appels" => "Appels de nuit et présences",
        "liaison" => "Fiches de liaison",
        "cas" => "Cas (élèves manquants)",
        "evenements" => "Événements de nuit",
        "absences_sorties" => "Absences et sorties",
        "journal_lectures" => "Journal des lectures sensibles",
        _ => "Autres données",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_semaine_commence_le_lundi() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(); // dimanche
        assert_eq!(lundi_de(d), NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
        assert_eq!(
            premier_du_mois(d),
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()
        );
    }

    #[test]
    fn les_jours_d_installation_se_lisent_ligne_par_ligne() {
        let l = jours_installation("2027-08-30 09:00 17:00\n\n2027-08-31 10:00 12:00").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(texte_jours(&l).lines().count(), 2);
        assert!(jours_installation("2027-08-30 09:00").is_none());
        assert!(jours_installation("demain 09:00 10:00").is_none());
        assert_eq!(creneaux_fermes("2027-08-30 12:00").unwrap().len(), 1);
    }

    #[test]
    fn le_rythme_et_l_occupation() {
        let r = rythme([true, false, false, false, false, false, true]);
        assert_eq!(resume_rythme(&r), "Lundi, Dimanche");
        assert_eq!(resume_rythme(&rythme([false; 7])), "Aucun soir");
        assert_eq!(taux_occupation(1, 3), Some(33));
        assert_eq!(taux_occupation(0, 0), None);
    }
}
