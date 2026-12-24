//! Logique d'écran des fiches de dialogue : libellés, bornes d'une étape, listes saisies.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};

use crate::noyau::temps::paris_vers_utc;

pub fn libelle_statut(code: &str) -> &'static str {
    match code {
        "attente_famille" => "Attente de la famille",
        "attente_second" => "Attente du second responsable",
        "conflit" => "Désaccord entre responsables",
        "attente_conseil" => "Attente du conseil de classe",
        "attente_decision" => "Attente de la décision",
        "attente_reponse" => "Attente de la réponse à la décision",
        "refusee" => "Décision refusée",
        "a_notifier" => "Décision à notifier",
        "delai_passe" => "Délai passé, à constater",
        "appel" => "Appel en cours",
        "definitive" => "Orientation définitive",
        "retiree" => "Fiche retirée",
        _ => "État inconnu",
    }
}

pub fn libelle_etape(nature: &str) -> &'static str {
    match nature {
        "demande_provisoire" => "Vœux provisoires",
        "avis_provisoire" => "Avis provisoire du conseil",
        "demande_definitive" => "Vœux définitifs",
        "proposition" => "Proposition du conseil",
        "decision" => "Décision",
        "acceptation" => "Réponse de la famille",
        "appel" => "Appel",
        _ => "Étape",
    }
}

pub const NATURES_ETAPE: [&str; 7] = [
    "demande_provisoire",
    "avis_provisoire",
    "demande_definitive",
    "proposition",
    "decision",
    "acceptation",
    "appel",
];

pub fn libelle_etat_campagne(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "En préparation",
        "active" => "Ouverte",
        "gelee" => "Gelée",
        "close" => "Close",
        "archivee" => "Abandonnée",
        _ => "État inconnu",
    }
}

pub fn libelle_avis(avis: &str) -> &'static str {
    match avis {
        "favorable" => "Favorable",
        "reserve" => "Réservé",
        "defavorable" => "Défavorable",
        _ => "Autre",
    }
}

pub const AVIS: [&str; 4] = ["favorable", "reserve", "defavorable", "autre"];

pub fn libelle_accord(etat: &str) -> &'static str {
    match etat {
        "en_attente_second" => "En attente du second responsable",
        "confirmee" => "Confirmée par les deux responsables",
        "accord_tacite" => "Accord réputé acquis",
        "conflit" => "Désaccord signalé",
        "resolue" => "Désaccord tranché",
        _ => "",
    }
}

pub fn libelle_etat_appel(etat: &str) -> &'static str {
    match etat {
        "ouvert" => "Ouvert",
        "transmis" => "Transmis à la commission",
        "decide" => "Jugé",
        "retire" => "Retiré par la famille",
        "clos" => "Clos",
        _ => "",
    }
}

pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Une étape s'ouvre à minuit le premier jour et ferme à 23 h 59 le dernier, heure de Paris.
pub fn bornes_etape(debut: &str, fin: &str) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let d = NaiveDate::parse_from_str(debut.trim(), "%Y-%m-%d").ok()?;
    let f = NaiveDate::parse_from_str(fin.trim(), "%Y-%m-%d").ok()?;
    if f < d {
        return None;
    }
    let minuit = NaiveTime::from_hms_opt(0, 0, 0)?;
    let soir = NaiveTime::from_hms_opt(23, 59, 0)?;
    Some((
        paris_vers_utc(d.and_time(minuit)),
        paris_vers_utc(f.and_time(soir)),
    ))
}

/// Une réponse possible par ligne (lignes vides et doublons écartés).
pub fn lignes(texte: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for l in texte.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !v.iter().any(|x| x == l) {
            v.push(l.to_string());
        }
    }
    v
}

/// Code technique d'une destination tiré de son libellé (`^[a-z][a-z0-9_]{1,39}$`).
pub fn code_de(libelle: &str) -> String {
    let mut s = String::new();
    for c in libelle.to_lowercase().chars() {
        let c = match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            autre => autre,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('_') {
            s.push('_');
        }
    }
    let mut s = s.trim_end_matches('_').to_string();
    if !s.starts_with(|c: char| c.is_ascii_lowercase()) {
        s = format!("d_{s}");
    }
    s.truncate(40);
    s.trim_end_matches('_').to_string()
}

/// Lit le fragment d'un lien personnel (`#l=<lien>&j=<jeton>`, avec ou sans `#`).
pub fn lire_lien(fragment: &str) -> Option<(uuid::Uuid, String)> {
    let mut lien = None;
    let mut jeton = None;
    for morceau in fragment.trim_start_matches('#').split('&') {
        match morceau.split_once('=') {
            Some(("l", v)) => lien = uuid::Uuid::parse_str(v).ok(),
            Some(("j", v)) if !v.is_empty() => jeton = Some(v.to_string()),
            _ => {}
        }
    }
    Some((lien?, jeton?))
}

/// Un texte facultatif : vide devient absent.
pub fn facultatif(t: &str) -> Option<String> {
    Some(t.trim().to_string()).filter(|x| !x.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_de_destination_conformes() {
        assert_eq!(
            code_de("2de générale et technologique"),
            "d_2de_generale_et_technologique"
        );
        assert_eq!(code_de("Première STMG"), "premiere_stmg");
        assert!(code_de(&"a".repeat(80)).len() <= 40);
    }

    #[test]
    fn bornes_d_une_etape() {
        assert!(bornes_etape("2027-03-10", "2027-03-09").is_none());
        let (o, f) = bornes_etape("2027-03-10", "2027-03-10").unwrap();
        assert!(f > o);
        assert_eq!(o.format("%d %H:%M").to_string(), "09 23:00");
    }

    #[test]
    fn fragment_d_un_lien_personnel() {
        let id = uuid::Uuid::from_u128(7);
        let attendu = Some((id, "abc".to_string()));
        assert_eq!(lire_lien(&format!("#l={id}&j=abc")), attendu);
        assert_eq!(lire_lien(&format!("l={id}&j=abc")), attendu);
        assert_eq!(lire_lien(&format!("#l={id}")), None);
        assert_eq!(lire_lien("#l=x&j=abc"), None);
    }

    #[test]
    fn choix_saisis_sans_doublon() {
        assert_eq!(lignes("Latin\n\n Grec \nLatin"), vec!["Latin", "Grec"]);
    }
}
