//! Libellés et contrôles des avis, commissions, liste d'attente et conditions.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};

pub const CONTEXTES_AVIS: [(&str, &str); 3] = [
    ("entretien", "Entretien"),
    ("commission", "Commission"),
    ("pedagogique", "Avis pédagogique"),
];

pub const SENS_AVIS: [(&str, &str); 4] = [
    ("favorable", "Favorable"),
    ("reserve", "Réservé"),
    ("defavorable", "Défavorable"),
    ("sans_avis", "Sans avis"),
];

/// Conditions de confirmation proposées à l'établissement (les codes sont ceux du serveur).
pub const CODES_CONDITIONS: [(&str, &str); 6] = [
    ("reponse_famille", "Réponse de la famille"),
    ("contrat_signe", "Contrat signé"),
    ("frais_payes", "Frais de dossier payés"),
    ("acompte_paye", "Acompte payé"),
    (
        "situation_financiere_examinee",
        "Situation financière examinée",
    ),
    ("passage", "Passage dans la classe supérieure"),
];

fn libelle<'a>(liste: &[(&str, &'a str)], code: &str) -> &'a str {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Autre", |(_, l)| l)
}

/// États d'une séance, tels que le serveur les enregistre.
pub fn libelle_statut_commission(code: &str) -> &'static str {
    libelle(
        &[
            ("preparee", "préparée"),
            ("tenue", "tenue"),
            ("cloturee", "close"),
        ],
        code,
    )
}

pub fn libelle_contexte_avis(code: &str) -> &'static str {
    libelle(&CONTEXTES_AVIS, code)
}

pub fn libelle_sens_avis(code: &str) -> &'static str {
    libelle(&SENS_AVIS, code)
}

pub fn texte_avis_valide(texte: &str) -> Option<String> {
    let t = texte.trim();
    (3..=2000)
        .contains(&t.chars().count())
        .then(|| t.to_string())
}

/// Intitulé et date de séance saisis (heure de Paris), ou le message à afficher.
pub fn saisie_commission(
    intitule: &str,
    date: &str,
    heure: &str,
    paris_vers_utc: impl Fn(NaiveDateTime) -> DateTime<Utc>,
) -> Result<(String, DateTime<Utc>), String> {
    let intitule = intitule.trim();
    if intitule.is_empty() {
        return Err("Donnez un intitulé à la commission.".into());
    }
    let d = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date de la séance.".to_string())?;
    let h = NaiveTime::parse_from_str(heure.trim(), "%H:%M")
        .map_err(|_| "Indiquez l'heure de la séance (par exemple 14:00).".to_string())?;
    Ok((intitule.to_string(), paris_vers_utc(d.and_time(h))))
}

/// Places d'une offre en une phrase.
pub fn phrase_places(capacite: Option<i64>, disponibles: Option<i64>, attente: i64) -> String {
    let places = match (capacite, disponibles) {
        (Some(c), Some(d)) => format!("{d} place(s) libre(s) sur {c}"),
        _ => "sans limite de places".to_string(),
    };
    format!("{places}, {attente} en liste d'attente")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_avis_et_texte() {
        assert_eq!(libelle_sens_avis("reserve"), "Réservé");
        assert_eq!(libelle_statut_commission("cloturee"), "close");
        assert_eq!(libelle_contexte_avis("x"), "Autre");
        assert_eq!(texte_avis_valide("  ok "), None);
        assert_eq!(texte_avis_valide(" bien ").as_deref(), Some("bien"));
    }

    #[test]
    fn saisie_de_commission() {
        let utc = |n: NaiveDateTime| n.and_utc();
        assert!(saisie_commission("", "2027-03-01", "14:00", utc).is_err());
        assert!(saisie_commission("6e", "", "14:00", utc).is_err());
        assert!(saisie_commission("6e", "2027-03-01", "25:00", utc).is_err());
        let (i, d) = saisie_commission(" 6e ", "2027-03-01", "14:00", utc).expect("complète");
        assert_eq!(i, "6e");
        assert_eq!(d.to_rfc3339(), "2027-03-01T14:00:00+00:00");
        assert_eq!(
            phrase_places(Some(30), Some(2), 4),
            "2 place(s) libre(s) sur 30, 4 en liste d'attente"
        );
        assert_eq!(
            phrase_places(None, None, 0),
            "sans limite de places, 0 en liste d'attente"
        );
    }
}
