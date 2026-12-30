//! Socle 50, lot E50-1 : règles pures de l'appel par demi-journée et du comptage des absences non justifiées.
//! Conception : `docs/socles/50_PREMIER_DEGRE.md` §5.

use chrono::{Datelike, Duration, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemiJournee {
    Matin,
    ApresMidi,
}

impl DemiJournee {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Matin => "matin",
            Self::ApresMidi => "apres_midi",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "matin" => Some(Self::Matin),
            "apres_midi" => Some(Self::ApresMidi),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatutAppel {
    Present,
    Absent,
    Retard,
}

impl StatutAppel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Absent => "absent",
            Self::Retard => "retard",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "present" => Some(Self::Present),
            "absent" => Some(Self::Absent),
            "retard" => Some(Self::Retard),
            _ => None,
        }
    }
}

/// Motifs codés d'absence : jamais de texte libre sur un enfant.
pub const MOTIFS_ABSENCE: [&str; 7] = [
    "inconnu",
    "maladie",
    "rdv_medical",
    "famille",
    "transport",
    "intemperies",
    "autre",
];

pub fn motif_connu(m: &str) -> bool {
    MOTIFS_ABSENCE.contains(&m)
}

/// Un motif est-il « légitime » au sens du contrôle de l'assiduité ? [V Code de l'éducation R131-5 : maladie
/// de l'enfant, maladie transmissible d'un membre de la famille, réunion solennelle de famille, empêchement
/// résultant de la difficulté accidentelle des communications, absence temporaire des personnes responsables
/// lorsque les enfants les suivent.] `autre` et `inconnu` ne le sont pas tant que la direction ne les a pas
/// requalifiés ; `rdv_medical` relève de la maladie, `intemperies` et `transport` des communications.
pub fn motif_legitime(m: &str) -> bool {
    matches!(
        m,
        "maladie" | "rdv_medical" | "famille" | "transport" | "intemperies"
    )
}

/// Ligne minimale d'un appel, telle que le comptage la lit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbsenceDemiJournee {
    pub jour: NaiveDate,
    pub demi_journee: DemiJournee,
    pub motif: String,
}

/// Bornes (incluses) de la période de comptage pour le jour de référence : mois civil du jour, ou trente jours
/// glissants qui se terminent ce jour-là.
pub fn periode_comptage(mois_mode: &str, jour: NaiveDate) -> (NaiveDate, NaiveDate) {
    if mois_mode == "glissant" {
        (jour - Duration::days(29), jour)
    } else {
        let debut = NaiveDate::from_ymd_opt(jour.year(), jour.month(), 1).unwrap_or(jour);
        let fin = if jour.month() == 12 {
            NaiveDate::from_ymd_opt(jour.year() + 1, 1, 1)
        } else {
            NaiveDate::from_ymd_opt(jour.year(), jour.month() + 1, 1)
        }
        .map(|d| d - Duration::days(1))
        .unwrap_or(jour);
        (debut, fin)
    }
}

/// Demi-journées d'absence **sans motif légitime** dans la période, une même demi-journée comptée une fois.
pub fn compter_non_justifiees(
    absences: &[AbsenceDemiJournee],
    debut: NaiveDate,
    fin: NaiveDate,
) -> usize {
    let mut vues: Vec<(NaiveDate, DemiJournee)> = Vec::new();
    for a in absences {
        if a.jour < debut || a.jour > fin || motif_legitime(&a.motif) {
            continue;
        }
        let k = (a.jour, a.demi_journee);
        if !vues.contains(&k) {
            vues.push(k);
        }
    }
    vues.len()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusLigne {
    HeureManquante,
    HeureInattendue,
    MotifInconnu,
    MotifSurPresent,
}

/// Cohérence d'une ligne : l'heure d'arrivée va avec le retard et seulement lui ; un motif ne se pose que sur
/// une absence ou un retard.
pub fn valider_ligne(statut: StatutAppel, avec_heure: bool, motif: &str) -> Result<(), RefusLigne> {
    if !motif_connu(motif) {
        return Err(RefusLigne::MotifInconnu);
    }
    match (statut, avec_heure) {
        (StatutAppel::Retard, false) => return Err(RefusLigne::HeureManquante),
        (StatutAppel::Present | StatutAppel::Absent, true) => {
            return Err(RefusLigne::HeureInattendue)
        }
        _ => {}
    }
    if statut == StatutAppel::Present && motif != "inconnu" {
        return Err(RefusLigne::MotifSurPresent);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
    }
    fn abs(d: u32, dj: DemiJournee, m: &str) -> AbsenceDemiJournee {
        AbsenceDemiJournee {
            jour: j(d),
            demi_journee: dj,
            motif: m.into(),
        }
    }

    #[test]
    fn periodes() {
        assert_eq!(periode_comptage("civil", j(15)), (j(1), j(30)));
        assert_eq!(
            periode_comptage("civil", NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()),
            (
                NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
            )
        );
        assert_eq!(periode_comptage("glissant", j(30)), (j(1), j(30)));
    }

    #[test]
    fn comptage_sans_motif_legitime_une_fois_par_demi_journee() {
        use DemiJournee::*;
        let v = [
            abs(2, Matin, "inconnu"),
            abs(2, Matin, "autre"),
            abs(2, ApresMidi, "inconnu"),
            abs(3, Matin, "maladie"),
            abs(4, Matin, "autre"),
            abs(30, Matin, "inconnu"),
        ];
        assert_eq!(compter_non_justifiees(&v, j(1), j(30)), 4);
        assert_eq!(compter_non_justifiees(&v, j(1), j(29)), 3);
        assert_eq!(compter_non_justifiees(&[], j(1), j(30)), 0);
    }

    #[test]
    fn lignes() {
        use StatutAppel::*;
        assert!(valider_ligne(Present, false, "inconnu").is_ok());
        assert!(valider_ligne(Absent, false, "maladie").is_ok());
        assert!(valider_ligne(Retard, true, "transport").is_ok());
        assert_eq!(
            valider_ligne(Retard, false, "inconnu"),
            Err(RefusLigne::HeureManquante)
        );
        assert_eq!(
            valider_ligne(Absent, true, "inconnu"),
            Err(RefusLigne::HeureInattendue)
        );
        assert_eq!(
            valider_ligne(Present, false, "maladie"),
            Err(RefusLigne::MotifSurPresent)
        );
        assert_eq!(
            valider_ligne(Absent, false, "texte libre"),
            Err(RefusLigne::MotifInconnu)
        );
    }
}
