//! Présentation de l'orientation : textes et heures de Paris, sans accès réseau (testés ci-dessous).

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc, Weekday};

/// `2027-05-26` → `26/05/2027`.
pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Dernier dimanche du mois (`mois` de 1 à 12).
fn dernier_dimanche(annee: i32, mois: u32) -> NaiveDate {
    let suivant = if mois == 12 {
        NaiveDate::from_ymd_opt(annee + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(annee, mois + 1, 1)
    }
    .unwrap_or_default();
    let mut j = suivant.pred_opt().unwrap_or_default();
    while j.weekday() != Weekday::Sun {
        j = j.pred_opt().unwrap_or_default();
    }
    j
}

/// Décalage de Paris par rapport à UTC, en heures, à cet instant : +2 de l'heure d'été (dernier dimanche de mars, 01 h UTC) au
/// dernier dimanche d'octobre (01 h UTC), +1 sinon.
fn decalage_paris(utc: DateTime<Utc>) -> i64 {
    let a = utc.year();
    let debut = dernier_dimanche(a, 3)
        .and_hms_opt(1, 0, 0)
        .unwrap_or_default()
        .and_utc();
    let fin = dernier_dimanche(a, 10)
        .and_hms_opt(1, 0, 0)
        .unwrap_or_default()
        .and_utc();
    if utc >= debut && utc < fin {
        2
    } else {
        1
    }
}

/// Heure de Paris saisie → instant UTC. `None` si l'heure n'existe pas (saut de mars) est ignoré : on prend l'heure d'hiver.
pub fn paris_vers_utc(jour: NaiveDate, heure: NaiveTime) -> DateTime<Utc> {
    let naif = jour.and_time(heure).and_utc();
    let essai = naif - Duration::hours(2);
    if decalage_paris(essai) == 2 {
        essai
    } else {
        naif - Duration::hours(1)
    }
}

/// Instant UTC → jour et heure de Paris.
pub fn utc_vers_paris(utc: DateTime<Utc>) -> (NaiveDate, NaiveTime) {
    let l = (utc + Duration::hours(decalage_paris(utc))).naive_utc();
    (l.date(), l.time())
}

/// `26/05/2027 de 09:00 à 12:00` (heure de Paris) ; sur plusieurs jours : `du … au …`.
pub fn plage_fr(debut: DateTime<Utc>, fin: DateTime<Utc>) -> String {
    let ((dj, dh), (fj, fh)) = (utc_vers_paris(debut), utc_vers_paris(fin));
    if dj == fj {
        format!(
            "{} de {} à {}",
            date_fr(dj),
            dh.format("%H:%M"),
            fh.format("%H:%M")
        )
    } else {
        format!(
            "du {} {} au {} {}",
            date_fr(dj),
            dh.format("%H:%M"),
            date_fr(fj),
            fh.format("%H:%M")
        )
    }
}

pub fn libelle_etat_activite(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "Brouillon",
        "publiee" => "Publiée",
        "tenue" => "Tenue",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn libelle_mode_public(m: &str) -> &'static str {
    if m == "volontaires" {
        "Sur inscription"
    } else {
        "Imposée à tout le public visé"
    }
}

pub fn libelle_presence(p: &str) -> &'static str {
    match p {
        "present" => "Présent",
        "absent" => "Absent",
        "excuse" => "Excusé",
        _ => "À pointer",
    }
}

pub const ETATS_PRESENCE: [(&str, &str); 3] = [
    ("present", "Présent"),
    ("absent", "Absent"),
    ("excuse", "Excusé"),
];

pub fn libelle_etat_entretien(c: &str) -> &'static str {
    match c {
        "demande" => "Demandé",
        "planifie" => "Planifié",
        "tenu" => "Tenu",
        "annule" => "Annulé",
        _ => "Inconnu",
    }
}

pub fn libelle_etat_rencontre(c: &str) -> &'static str {
    match c {
        "attendue" => "À proposer",
        "proposee" => "Proposée",
        "confirmee" => "Confirmée",
        "faite" => "Faite",
        "refusee" => "Refusée",
        "impossible" => "Impossible",
        _ => "Inconnu",
    }
}

pub fn libelle_nature_carnet(c: &str) -> &'static str {
    match c {
        "reflexion" => "Réflexion",
        "interet" => "Centre d'intérêt",
        "retour_activite" => "Retour d'activité",
        "document" => "Document",
        "formation" => "Formation",
        _ => "Note",
    }
}

pub fn libelle_visibilite_carnet(c: &str) -> &'static str {
    match c {
        "privee" => "Privée",
        "partagee_equipe" => "Partagée avec l'équipe",
        "partagee_famille" => "Partagée avec la famille",
        _ => "Inconnue",
    }
}

/// Demi-journées planifiées sur prévues : « 2 sur 4 », avec « à combler » si aucune activité.
pub fn libelle_couverture(planifiees: i64, prevues: i16, trou: bool) -> String {
    if trou {
        format!("0 sur {prevues} (à combler)")
    } else {
        format!("{planifiees} sur {prevues}")
    }
}

/// Jour (`AAAA-MM-JJ`) et heure (`HH:MM`) de Paris saisis à l'écran, vers l'instant UTC ; `None` si vide ou invalide.
pub fn instant_depuis_saisie(jour: &str, heure: &str) -> Option<DateTime<Utc>> {
    let j = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d").ok()?;
    let h = NaiveTime::parse_from_str(heure.trim(), "%H:%M").ok()?;
    Some(paris_vers_utc(j, h))
}

/// Fragment d'un lien nominatif : `#l={identifiant}&j={jeton}`.
pub fn lire_lien_ori(fragment: &str) -> Option<(uuid::Uuid, String)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_et_heure_de_paris() {
        assert!(instant_depuis_saisie("", "10:00").is_none());
        assert!(instant_depuis_saisie("2027-01-12", "bidon").is_none());
        let hiver = instant_depuis_saisie("2027-01-12", "10:00").unwrap();
        assert_eq!(hiver.format("%H:%M").to_string(), "09:00");
        let ete = instant_depuis_saisie("2027-07-12", "10:00").unwrap();
        assert_eq!(ete.format("%H:%M").to_string(), "08:00");
        let (j, h) = utc_vers_paris(ete);
        assert_eq!(date_fr(j), "12/07/2027");
        assert_eq!(h.format("%H:%M").to_string(), "10:00");
    }

    #[test]
    fn libelles() {
        assert_eq!(libelle_etat_rencontre("confirmee"), "Confirmée");
        assert_eq!(libelle_etat_entretien("planifie"), "Planifié");
        assert_eq!(libelle_couverture(0, 4, true), "0 sur 4 (à combler)");
        assert_eq!(libelle_couverture(2, 4, false), "2 sur 4");
    }
}
