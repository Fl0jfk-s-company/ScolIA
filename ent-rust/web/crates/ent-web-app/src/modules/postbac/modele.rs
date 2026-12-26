//! Présentation du post-bac (unités, CPGE, colles) : textes, tons et conversions, sans accès réseau (testés ci-dessous).
//! Les créneaux de colle se saisissent à l'heure de Paris et voyagent en UTC (règle d'heure d'été de l'Union européenne).

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc, Weekday};
use ent_web_ui::TonEtat;

pub fn libelle_nature(nature: &str) -> &'static str {
    match nature {
        "section_bts" => "Section de BTS",
        "cpge" => "CPGE",
        "ufa" => "UFA (unité de formation par apprentissage)",
        "cfa" => "CFA",
        _ => "Unité",
    }
}

pub fn libelle_modele(modele: Option<&str>) -> &'static str {
    match modele {
        Some("m1_ufa") => "M1 : adossée à un CFA partenaire",
        Some("m2_cfa") => "M2 : l'établissement est CFA",
        _ => "Sans apprentissage",
    }
}

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "scolaire" => "Scolaires",
        "etudiant" => "Étudiants",
        "apprenti" => "Apprentis",
        "apprenti_sans_contrat" => "Apprentis sans contrat",
        "stagiaire_formation_continue" => "Formation continue",
        "autre" => "Autre statut",
        _ => "Statut à préciser",
    }
}

pub fn libelle_sous_public(nature: &str) -> &'static str {
    match nature {
        "apprentis" => "apprentis",
        "scolaires" => "scolaires",
        _ => "mixte",
    }
}

pub fn libelle_etat_colloscope(etat: &str) -> &'static str {
    match etat {
        "propose" => "Proposition (non publiée)",
        "publie" => "Publié",
        "remplace" => "Remplacé",
        _ => "État à préciser",
    }
}

/// « Version 2 (saisie) », « Version 1 (rotation automatique) ».
pub fn etiquette_colloscope(version: i32, origine: &str) -> String {
    format!(
        "Version {version} ({})",
        if origine == "algorithme" {
            "rotation proposée"
        } else {
            "saisie"
        }
    )
}

pub fn ton_colloscope(etat: &str) -> TonEtat {
    match etat {
        "publie" => TonEtat::Ok,
        "propose" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_etat_colle(etat: &str) -> &'static str {
    match etat {
        "proposee" => "Proposée",
        "prevue" => "Prévue",
        "faite" => "Faite",
        "reportee" => "Reportée",
        "annulee" => "Annulée",
        _ => "À préciser",
    }
}

pub fn ton_colle(etat: &str) -> TonEtat {
    match etat {
        "faite" => TonEtat::Ok,
        "prevue" | "proposee" => TonEtat::Info,
        "reportee" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Durée en minutes vers « 1 h 30 », « 45 min ».
pub fn duree(minutes: i64) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02}"),
    }
}

fn dernier_dimanche(annee: i32, mois: u32) -> NaiveDate {
    let mut d = NaiveDate::from_ymd_opt(annee, mois, 31).unwrap_or(NaiveDate::MIN);
    while d.weekday() != Weekday::Sun {
        d -= Duration::days(1);
    }
    d
}

/// Heure d'été de Paris à cet instant UTC (du dernier dimanche de mars à 01 h UTC au dernier dimanche d'octobre à 01 h UTC).
fn est_ete(utc: DateTime<Utc>) -> bool {
    let a = utc.year();
    let debut = Utc.from_utc_datetime(
        &dernier_dimanche(a, 3)
            .and_hms_opt(1, 0, 0)
            .unwrap_or_default(),
    );
    let fin = Utc.from_utc_datetime(
        &dernier_dimanche(a, 10)
            .and_hms_opt(1, 0, 0)
            .unwrap_or_default(),
    );
    utc >= debut && utc < fin
}

/// « 2026-10-05 16:00 » (heure de Paris) vers l'instant UTC ; `None` si le format est faux.
pub fn creneau_paris_vers_utc(saisie: &str) -> Option<DateTime<Utc>> {
    let t = saisie.trim().replace('T', " ");
    let local = NaiveDateTime::parse_from_str(&t, "%Y-%m-%d %H:%M").ok()?;
    let ete = Utc.from_utc_datetime(&(local - Duration::hours(2)));
    Some(if est_ete(ete) {
        ete
    } else {
        Utc.from_utc_datetime(&(local - Duration::hours(1)))
    })
}

/// Instant UTC vers « 05/10 16:00 » à l'heure de Paris.
pub fn heure_paris(utc: DateTime<Utc>) -> String {
    let decalage = if est_ete(utc) { 2 } else { 1 };
    (utc + Duration::hours(decalage))
        .format("%d/%m %H:%M")
        .to_string()
}

/// Note saisie (« 12 », « 12,5 ») vers un nombre de 0 à 20, au quart de point près ; vide = pas de note.
pub fn note_depuis(saisie: &str) -> Result<Option<f64>, String> {
    let t = saisie.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    let n: f64 = t
        .parse()
        .map_err(|_| "Note au format 12 ou 12,5.".to_string())?;
    if !(0.0..=20.0).contains(&n) {
        return Err("La note est comprise entre 0 et 20.".to_string());
    }
    Ok(Some((n * 4.0).round() / 4.0))
}

pub fn texte_note(n: f64) -> String {
    let t = format!("{n:.2}").replace('.', ",");
    t.trim_end_matches('0').trim_end_matches(',').to_string()
}

/// Un trinôme réunit deux ou trois étudiants distincts.
pub fn membres_valides(membres: &[uuid::Uuid]) -> Result<(), String> {
    if !(2..=3).contains(&membres.len()) {
        return Err("Un trinôme réunit deux ou trois étudiants.".to_string());
    }
    let mut v = membres.to_vec();
    v.sort();
    v.dedup();
    if v.len() != membres.len() {
        return Err("Un étudiant ne figure qu'une fois dans un trinôme.".to_string());
    }
    Ok(())
}

/// Premier jour du mois d'une date.
pub fn debut_de_mois(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

/// Code d'unité : majuscules, chiffres, tiret et souligné (30 caractères au plus), comme la base l'exige.
pub fn code_unite_valide(code: &str) -> bool {
    let c = code.trim();
    !c.is_empty()
        && c.len() <= 30
        && c.chars()
            .next()
            .is_some_and(|p| p.is_ascii_uppercase() || p.is_ascii_digit())
        && c.chars()
            .all(|x| x.is_ascii_uppercase() || x.is_ascii_digit() || x == '-' || x == '_')
}

/// Résultats de concours proposés à la saisie (mêmes codes que le serveur).
pub const RESULTATS_CONCOURS: [&str; 6] = [
    "admissible",
    "non_admissible",
    "liste_complementaire",
    "admis",
    "non_admis",
    "integre",
];

pub fn libelle_resultat_concours(code: &str) -> &'static str {
    match code {
        "admissible" => "Admissible",
        "non_admissible" => "Non admissible",
        "liste_complementaire" => "Sur liste complémentaire",
        "admis" => "Admis",
        "non_admis" => "Non admis",
        "integre" => "Intégré",
        _ => "Inconnu",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creneau_d_ete_et_d_hiver() {
        // Octobre 2026 : heure d'été (UTC+2). Janvier 2027 : heure d'hiver (UTC+1).
        let ete = creneau_paris_vers_utc("2026-10-05 16:00").unwrap();
        assert_eq!(ete.to_rfc3339(), "2026-10-05T14:00:00+00:00");
        let hiver = creneau_paris_vers_utc("2027-01-11T16:00").unwrap();
        assert_eq!(hiver.to_rfc3339(), "2027-01-11T15:00:00+00:00");
        assert_eq!(heure_paris(ete), "05/10 16:00");
        assert_eq!(heure_paris(hiver), "11/01 16:00");
    }

    #[test]
    fn bascule_de_fin_octobre() {
        // Le 25 octobre 2026 (dernier dimanche) à 03 h UTC il est 04 h à Paris avant 03 h 00 locale... : hiver dès 01 h UTC.
        assert_eq!(
            heure_paris(Utc.with_ymd_and_hms(2026, 10, 25, 0, 30, 0).unwrap()),
            "25/10 02:30"
        );
        assert_eq!(
            heure_paris(Utc.with_ymd_and_hms(2026, 10, 25, 1, 30, 0).unwrap()),
            "25/10 02:30"
        );
    }

    #[test]
    fn creneau_mal_forme_refuse() {
        assert!(creneau_paris_vers_utc("demain").is_none());
        assert!(creneau_paris_vers_utc("2026-13-05 16:00").is_none());
    }

    #[test]
    fn notes_au_quart_de_point() {
        assert_eq!(note_depuis("12,4"), Ok(Some(12.5)));
        assert_eq!(note_depuis(" "), Ok(None));
        assert!(note_depuis("21").is_err());
        assert!(note_depuis("abc").is_err());
        assert_eq!(texte_note(12.5), "12,5");
        assert_eq!(texte_note(13.0), "13");
    }

    #[test]
    fn durees_lisibles() {
        assert_eq!(duree(45), "45 min");
        assert_eq!(duree(60), "1 h");
        assert_eq!(duree(90), "1 h 30");
    }

    #[test]
    fn trinome_deux_ou_trois_distincts() {
        let (a, b, c, d) = (
            uuid::Uuid::from_u128(1),
            uuid::Uuid::from_u128(2),
            uuid::Uuid::from_u128(3),
            uuid::Uuid::from_u128(4),
        );
        assert!(membres_valides(&[a]).is_err());
        assert!(membres_valides(&[a, a]).is_err());
        assert!(membres_valides(&[a, b, c, d]).is_err());
        assert!(membres_valides(&[a, b]).is_ok());
        assert!(membres_valides(&[a, b, c]).is_ok());
    }

    #[test]
    fn code_d_unite_comme_la_base() {
        assert!(code_unite_valide("MPSI-1"));
        assert!(!code_unite_valide("mpsi"));
        assert!(!code_unite_valide("-X"));
        assert!(!code_unite_valide(""));
    }

    #[test]
    fn debut_de_mois_ok() {
        assert_eq!(
            debut_de_mois(NaiveDate::from_ymd_opt(2026, 11, 17).unwrap()),
            NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()
        );
    }
}
