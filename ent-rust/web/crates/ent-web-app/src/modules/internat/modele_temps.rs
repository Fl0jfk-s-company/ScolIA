//! Logique pure des études et activités du soir de l'internat (socle 41, lot I4).

use chrono::NaiveDate;
use ent_types::internat_vie::{TempsDto, TempsSaisieDto};
use ent_web_ui::TonEtat;

use crate::noyau::temps::{lire_heure, paris_vers_utc};

pub const NATURES_TEMPS: [(&str, &str); 2] = [("etude", "Étude"), ("activite", "Activité")];

pub fn libelle_nature_temps(code: &str) -> String {
    NATURES_TEMPS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

pub fn libelle_pointage(code: Option<&str>) -> &'static str {
    match code {
        Some("present") => "Présent",
        Some("absent") => "Absent",
        _ => "Pas encore pointé",
    }
}

pub fn ton_pointage(code: Option<&str>) -> TonEtat {
    match code {
        Some("present") => TonEtat::Ok,
        Some("absent") => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

/// « 12 inscrits sur 20 places », ou « 12 inscrits » sans limite.
pub fn resume_inscrits(t: &TempsDto) -> String {
    let n = t.nb_inscrits.unwrap_or(t.inscrits.len() as i64);
    match t.places {
        Some(p) => format!("{n} inscrit(s) sur {p} place(s)"),
        None => format!("{n} inscrit(s)"),
    }
}

/// Une étude ou une activité à créer : nature, libellé, lieu facultatif, jour, heures de Paris, places facultatives.
pub fn composer_temps(
    nature: &str,
    libelle: &str,
    lieu: &str,
    date: &str,
    debut: &str,
    fin: &str,
    places: &str,
) -> Result<TempsSaisieDto, &'static str> {
    if !NATURES_TEMPS.iter().any(|(c, _)| *c == nature) {
        return Err("Choisissez étude ou activité.");
    }
    let l = libelle.trim();
    if l.is_empty() || l.chars().count() > 120 {
        return Err("Le libellé est requis (120 caractères au plus).");
    }
    let d = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").map_err(|_| "Indiquez le jour.")?;
    let h1 = lire_heure(debut.trim()).ok_or("Indiquez l'heure de début (HH:MM).")?;
    let h2 = lire_heure(fin.trim()).ok_or("Indiquez l'heure de fin (HH:MM).")?;
    if h2 <= h1 {
        return Err("La fin doit suivre le début.");
    }
    let places = if places.trim().is_empty() {
        None
    } else {
        let n: i16 = places
            .trim()
            .parse()
            .map_err(|_| "Le nombre de places est un entier.")?;
        if !(1..=500).contains(&n) {
            return Err("Le nombre de places va de 1 à 500.");
        }
        Some(n)
    };
    let lieu = lieu.trim();
    Ok(TempsSaisieDto {
        nature: nature.to_string(),
        libelle: l.to_string(),
        lieu: (!lieu.is_empty()).then(|| lieu.to_string()),
        debut: paris_vers_utc(d.and_time(h1)),
        fin: paris_vers_utc(d.and_time(h2)),
        encadrant_user_id: None,
        places,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creation_d_un_temps() {
        assert!(composer_temps("zzz", "Étude", "", "2026-12-15", "19:00", "20:00", "").is_err());
        assert!(composer_temps("etude", " ", "", "2026-12-15", "19:00", "20:00", "").is_err());
        assert!(composer_temps("etude", "Étude", "", "2026-12-15", "20:00", "19:00", "").is_err());
        assert!(composer_temps("etude", "Étude", "", "2026-12-15", "19:00", "20:00", "0").is_err());
        assert!(composer_temps("etude", "Étude", "", "15/12", "19:00", "20:00", "").is_err());
        let t = composer_temps(
            "activite",
            " Atelier ",
            " Foyer ",
            "2026-12-15",
            "19:00",
            "20:30",
            "12",
        )
        .unwrap();
        assert_eq!(t.libelle, "Atelier");
        assert_eq!(t.lieu.as_deref(), Some("Foyer"));
        assert_eq!(t.places, Some(12));
        assert_eq!(t.debut.format("%H:%M").to_string(), "18:00");
    }

    #[test]
    fn libelles() {
        assert_eq!(libelle_nature_temps("etude"), "Étude");
        assert_eq!(libelle_pointage(None), "Pas encore pointé");
        assert!(matches!(ton_pointage(Some("absent")), TonEtat::Mal));
    }
}
