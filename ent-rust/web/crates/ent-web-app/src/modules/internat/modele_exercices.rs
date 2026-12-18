//! Logique pure des exercices de sécurité de l'internat (socle 41, lot I5) : libellés, formulaire d'enregistrement.

use chrono::NaiveDate;
use ent_types::internat_securite::{ExerciceDto, ExerciceSaisieDto};
use uuid::Uuid;

use crate::noyau::temps::{lire_heure, paris_vers_utc};

pub const TYPES_EXERCICE: [(&str, &str); 3] = [
    ("evacuation", "Évacuation"),
    ("confinement", "Confinement"),
    ("alerte_reelle", "Alerte réelle"),
];

pub fn libelle_type_exercice(code: &str) -> String {
    TYPES_EXERCICE
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

/// « 4 min 30 s ».
pub fn duree_lisible(secondes: i32) -> String {
    let (m, s) = (secondes / 60, secondes % 60);
    match (m, s) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// Écart entre les attendus et les présents comptés : dit tel quel, jamais lissé.
pub fn resume_effectifs(e: &ExerciceDto) -> Option<String> {
    match (e.attendus, e.presents_comptes) {
        (Some(a), Some(p)) => Some(format!("{p} présents comptés sur {a} attendus")),
        (None, Some(p)) => Some(format!("{p} présents comptés")),
        (Some(a), None) => Some(format!("{a} attendus, non comptés")),
        (None, None) => None,
    }
}

/// Exercice à enregistrer : bâtiment, type, date et heure de Paris, durée en minutes (1 à 240), comptage facultatif.
pub fn composer_exercice(
    batiment: &str,
    type_exercice: &str,
    date: &str,
    heure: &str,
    minutes: &str,
    presents: &str,
    observations: &str,
) -> Result<ExerciceSaisieDto, &'static str> {
    let batiment_id = Uuid::parse_str(batiment).map_err(|_| "Choisissez le bâtiment.")?;
    if !TYPES_EXERCICE.iter().any(|(c, _)| *c == type_exercice) {
        return Err("Choisissez le type d'exercice.");
    }
    let d = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").map_err(|_| "Indiquez la date.")?;
    let h = lire_heure(heure.trim()).ok_or("Indiquez l'heure (HH:MM).")?;
    let m: i32 = minutes
        .trim()
        .parse()
        .map_err(|_| "Indiquez la durée en minutes.")?;
    if !(1..=240).contains(&m) {
        return Err("La durée va de 1 à 240 minutes.");
    }
    let presents_comptes = if presents.trim().is_empty() {
        None
    } else {
        let n: i32 = presents
            .trim()
            .parse()
            .map_err(|_| "Le nombre de présents est un entier.")?;
        if !(0..=2000).contains(&n) {
            return Err("Le nombre de présents est incohérent.");
        }
        Some(n)
    };
    let o = observations.trim();
    if o.chars().count() > 1000 {
        return Err("Les observations sont limitées à 1 000 caractères.");
    }
    Ok(ExerciceSaisieDto {
        batiment_id,
        type_exercice: type_exercice.to_string(),
        a: paris_vers_utc(d.and_time(h)),
        duree_secondes: m * 60,
        appel_id: None,
        presents_comptes,
        observations: (!o.is_empty()).then(|| o.to_string()),
        remplace_id: None,
        motif_correction: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulaire_d_exercice() {
        let b = Uuid::from_u128(1).to_string();
        assert!(composer_exercice("", "evacuation", "2026-12-14", "21:00", "5", "", "").is_err());
        assert!(composer_exercice(&b, "zzz", "2026-12-14", "21:00", "5", "", "").is_err());
        assert!(composer_exercice(&b, "evacuation", "14/12", "21:00", "5", "", "").is_err());
        assert!(composer_exercice(&b, "evacuation", "2026-12-14", "21:00", "0", "", "").is_err());
        assert!(composer_exercice(&b, "evacuation", "2026-12-14", "21:00", "241", "", "").is_err());
        assert!(composer_exercice(&b, "evacuation", "2026-12-14", "21:00", "5", "x", "").is_err());
        let e = composer_exercice(
            &b,
            "confinement",
            "2026-12-14",
            "21:00",
            "5",
            " 48 ",
            " ras ",
        )
        .unwrap();
        assert_eq!(e.duree_secondes, 300);
        assert_eq!(e.presents_comptes, Some(48));
        assert_eq!(e.observations.as_deref(), Some("ras"));
        // 21 h à Paris en décembre = 20 h UTC.
        assert_eq!(e.a.format("%H:%M").to_string(), "20:00");
    }

    #[test]
    fn libelles() {
        assert_eq!(duree_lisible(45), "45 s");
        assert_eq!(duree_lisible(300), "5 min");
        assert_eq!(duree_lisible(270), "4 min 30 s");
        assert_eq!(libelle_type_exercice("alerte_reelle"), "Alerte réelle");
        assert_eq!(libelle_type_exercice("zzz"), "zzz");
    }
}
