//! Logique pure des écrans IN3 et IN4 : libellés et contrôles locaux. Le serveur reste juge des valeurs.

use chrono::NaiveTime;

fn paires(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, v)| (c.to_string(), v.to_string()))
        .collect()
}

pub fn options_reponses() -> Vec<(String, String)> {
    paires(&[
        ("corrigee", "C'est corrigé"),
        ("expliquee", "Expliqué à la famille"),
        ("sans_suite", "Sans suite"),
    ])
}

pub fn libelle_reponse(c: &str) -> &'static str {
    match c {
        "corrigee" => "Corrigé",
        "expliquee" => "Expliqué",
        "sans_suite" => "Classé sans suite",
        _ => "Réponse reçue",
    }
}

pub fn libelle_origine(o: &str) -> &'static str {
    match o {
        "eleve" => "l'élève",
        _ => "la famille",
    }
}

pub fn options_motifs_impossible() -> Vec<(String, String)> {
    paires(&[
        ("materiel", "Matériel manquant"),
        ("temps", "Pas le temps"),
        ("absence_accompagnant", "Accompagnant absent"),
        ("autre", "Autre raison"),
    ])
}

pub fn options_types_accompagnement() -> Vec<(String, String)> {
    paires(&[
        ("individuelle", "Individuelle"),
        ("mutualisee", "Mutualisée"),
        ("collective", "Collective"),
    ])
}

pub fn libelle_type_accompagnement(c: &str) -> &'static str {
    match c {
        "individuelle" => "Individuelle",
        "mutualisee" => "Mutualisée",
        "collective" => "Collective",
        _ => "—",
    }
}

pub fn options_motifs_fin() -> Vec<(String, String)> {
    paires(&[
        ("fin_notification", "Fin de la notification"),
        ("depart_eleve", "Départ de l'élève"),
        ("changement_accompagnant", "Changement d'accompagnant"),
        ("fin_mission", "Fin de mission"),
        ("autre", "Autre"),
    ])
}

const JOURS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];

pub fn options_jours() -> Vec<(String, String)> {
    (1..)
        .zip(JOURS)
        .map(|(n, j)| (n.to_string(), j.to_string()))
        .collect()
}

pub fn libelle_jour(n: i16) -> &'static str {
    usize::try_from(n - 1)
        .ok()
        .and_then(|i| JOURS.get(i).copied())
        .unwrap_or("—")
}

/// « 2 h 30 », « 45 min ».
pub fn duree(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02}"),
    }
}

/// Heures par semaine saisies (« 6 » ou « 7,5 ») en minutes, bornées comme le serveur (0 à 60 h).
pub fn minutes_depuis_heures(saisie: &str) -> Result<i32, &'static str> {
    let h: f64 = saisie
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| "Indiquez un nombre d'heures par semaine.")?;
    if !(0.0..=60.0).contains(&h) {
        return Err("Entre 0 et 60 heures par semaine.");
    }
    Ok((h * 60.0).round() as i32)
}

/// Une plage saisie : (jour 1 à 7, début, fin), fin après début.
pub fn plage(
    jour: &str,
    debut: &str,
    fin: &str,
) -> Result<(i16, NaiveTime, NaiveTime), &'static str> {
    let jour: i16 = jour.parse().map_err(|_| "Choisissez un jour.")?;
    let heure =
        |s: &str| NaiveTime::parse_from_str(s, "%H:%M").map_err(|_| "Heure attendue (08:30).");
    let (d, f) = (heure(debut)?, heure(fin)?);
    if f <= d {
        return Err("La fin doit être après le début.");
    }
    Ok((jour, d, f))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_durees_se_lisent() {
        assert_eq!(duree(45), "45 min");
        assert_eq!(duree(120), "2 h");
        assert_eq!(duree(150), "2 h 30");
    }

    #[test]
    fn les_heures_notifiees_sont_bornees() {
        assert_eq!(minutes_depuis_heures("7,5"), Ok(450));
        assert!(minutes_depuis_heures("61").is_err());
        assert!(minutes_depuis_heures("x").is_err());
    }

    #[test]
    fn une_plage_finit_apres_son_debut() {
        assert!(plage("1", "08:00", "09:00").is_ok());
        assert!(plage("1", "09:00", "09:00").is_err());
        assert_eq!(libelle_jour(5), "Vendredi");
        assert_eq!(libelle_jour(0), "—");
    }
}
