//! Présentation de l'orientation : textes, sans accès réseau (testés ci-dessous).

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc, Weekday};

pub const SECTIONS: [(&str, &str); 9] = [
    ("plan", "Plan de l'année"),
    ("activites", "Activités"),
    ("rencontres", "Rencontres et entretiens"),
    ("intervenants", "Intervenants"),
    ("calendrier", "Calendrier"),
    ("parametres", "Paramètres"),
    ("types", "Types d'activités"),
    ("avenir", "Fiche Avenir"),
    ("formations", "Formations cibles"),
];

pub const STATUTS_FORMATION: [(&str, &str); 6] = [
    ("public", "Public"),
    ("prive_contrat", "Privé sous contrat"),
    ("prive_hors_contrat", "Privé hors contrat"),
    ("apprentissage", "Apprentissage"),
    ("superieur", "Enseignement supérieur"),
    ("autre", "Autre"),
];

pub fn libelle_annee(libelle: &str, courante: bool) -> String {
    if courante {
        format!("{libelle} (courante)")
    } else {
        libelle.to_string()
    }
}

pub fn libelle_statut_formation(code: &str) -> String {
    STATUTS_FORMATION
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub fn libelle_mode(mode: &str) -> &'static str {
    match mode {
        "reel" => "Réel : les envois aux familles sont autorisés",
        _ => "Doublon : tenu en parallèle d'un autre logiciel, aucun envoi aux familles",
    }
}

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

pub const NATURES_ENTRETIEN: [(&str, &str); 4] = [
    ("orientation", "Entretien d'orientation"),
    ("rencontre_obligatoire", "Rencontre obligatoire"),
    ("projet_motive", "Projet motivé"),
    ("reorientation", "Réorientation"),
];

pub const ETATS_RENCONTRE: [(&str, &str); 5] = [
    ("attendue", "À proposer"),
    ("proposee", "Proposée"),
    ("faite", "Faite"),
    ("refusee", "Refusée"),
    ("impossible", "Impossible"),
];

pub fn libelle_nature_entretien(c: &str) -> &'static str {
    NATURES_ENTRETIEN
        .iter()
        .find(|(k, _)| *k == c)
        .map_or("Entretien", |(_, l)| l)
}

pub fn libelle_etat_rencontre(c: &str) -> &'static str {
    ETATS_RENCONTRE
        .iter()
        .find(|(k, _)| *k == c)
        .map_or("Inconnu", |(_, l)| l)
}

pub fn libelle_etat_entretien(c: &str) -> &'static str {
    match c {
        "demande" => "Demandé",
        "fixe" => "Rendez-vous fixé",
        "tenu" => "Tenu",
        "annule" => "Annulé",
        _ => "Inconnu",
    }
}

/// Jour (`AAAA-MM-JJ`) et heure (`HH:MM`) de Paris saisis à l'écran, vers l'instant UTC ; `None` si l'un est vide ou invalide.
pub fn instant_depuis_saisie(jour: &str, heure: &str) -> Option<DateTime<Utc>> {
    let j = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d").ok()?;
    let h = NaiveTime::parse_from_str(heure.trim(), "%H:%M").ok()?;
    Some(paris_vers_utc(j, h))
}

pub fn libelle_etat_activite(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "Brouillon",
        "publiee" => "Publiée",
        "tenue" => "Tenue",
        "bilan" => "Bilan fait",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn libelle_presence(p: &str) -> &'static str {
    match p {
        "present" => "Présent",
        "absent" => "Absent",
        "excuse" => "Absent excusé",
        _ => "Non pointé",
    }
}

pub fn libelle_inscription(i: &str) -> &'static str {
    match i {
        "imposee" => "Imposée",
        "volontaire" => "Volontaire",
        _ => "Liste d'attente",
    }
}

/// Texte de l'écart de couverture : « il manque 2 demi-journées », « complet », « 1 de plus que prévu ».
pub fn libelle_ecart(ecart: i32) -> String {
    match ecart {
        0 => "Objectif atteint".to_string(),
        e if e < 0 => format!(
            "Il manque {} demi-journée{}",
            -e,
            if e == -1 { "" } else { "s" }
        ),
        e => format!("{e} de plus que prévu"),
    }
}

/// Code de type d'activité déduit d'un libellé : minuscules, sans accent, tirets bas (2 à 40 caractères).
pub fn code_depuis_libelle(libelle: &str) -> String {
    let mut s = String::new();
    for c in libelle.trim().to_lowercase().chars() {
        let c = match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('_') && !s.is_empty() {
            s.push('_');
        }
    }
    let s = s.trim_end_matches('_');
    let s: String = s.chars().take(40).collect();
    let s = s.trim_end_matches('_').to_string();
    if s.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("t_{s}").chars().take(40).collect()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_de_rendez_vous_et_libelles_or3() {
        assert!(instant_depuis_saisie("", "10:00").is_none());
        assert!(instant_depuis_saisie("2027-01-12", "bidon").is_none());
        // Janvier : Paris = UTC+1.
        let i = instant_depuis_saisie("2027-01-12", "10:00").unwrap();
        assert_eq!(i.format("%H:%M").to_string(), "09:00");
        assert_eq!(libelle_etat_rencontre("faite"), "Faite");
        assert_eq!(libelle_etat_entretien("tenu"), "Tenu");
        assert_eq!(libelle_nature_entretien("projet_motive"), "Projet motivé");
    }

    #[test]
    fn le_code_se_deduit_du_libelle() {
        assert_eq!(
            code_depuis_libelle("Visite d'entreprise"),
            "visite_d_entreprise"
        );
        assert_eq!(code_depuis_libelle("  Été & métiers !  "), "ete_metiers");
        assert_eq!(
            code_depuis_libelle("3e prépa-métiers"),
            "t_3e_prepa_metiers"
        );
        assert!(code_depuis_libelle(&"a".repeat(90)).len() <= 40);
    }

    #[test]
    fn heure_de_paris_ete_et_hiver() {
        let h = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let d = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).unwrap();
        // Hiver : 09:00 à Paris = 08:00 UTC ; été : 09:00 à Paris = 07:00 UTC.
        assert_eq!(
            paris_vers_utc(d(2027, 1, 14), h(9, 0)).to_rfc3339(),
            "2027-01-14T08:00:00+00:00"
        );
        assert_eq!(
            paris_vers_utc(d(2027, 6, 10), h(9, 0)).to_rfc3339(),
            "2027-06-10T07:00:00+00:00"
        );
        // Retour : l'aller-retour redonne la saisie, y compris autour des changements d'heure (2027 : 28 mars, 31 octobre).
        for (j, hh) in [
            (d(2027, 3, 27), h(23, 30)),
            (d(2027, 3, 29), h(0, 30)),
            (d(2027, 10, 30), h(23, 30)),
            (d(2027, 11, 1), h(8, 0)),
            (d(2027, 7, 1), h(14, 15)),
        ] {
            assert_eq!(utc_vers_paris(paris_vers_utc(j, hh)), (j, hh));
        }
        assert_eq!(
            plage_fr(
                paris_vers_utc(d(2027, 5, 26), h(9, 0)),
                paris_vers_utc(d(2027, 5, 26), h(12, 0))
            ),
            "26/05/2027 de 09:00 à 12:00"
        );
        assert!(plage_fr(
            paris_vers_utc(d(2027, 5, 26), h(9, 0)),
            paris_vers_utc(d(2027, 5, 27), h(12, 0))
        )
        .starts_with("du 26/05/2027"));
    }

    #[test]
    fn libelles_de_l_activite() {
        assert_eq!(libelle_etat_activite("annulee"), "Annulée");
        assert_eq!(libelle_presence("excuse"), "Absent excusé");
        assert_eq!(libelle_inscription("attente"), "Liste d'attente");
        assert_eq!(libelle_ecart(0), "Objectif atteint");
        assert_eq!(libelle_ecart(-1), "Il manque 1 demi-journée");
        assert_eq!(libelle_ecart(-3), "Il manque 3 demi-journées");
        assert_eq!(libelle_ecart(2), "2 de plus que prévu");
    }

    #[test]
    fn dates_et_modes() {
        assert_eq!(
            date_fr(NaiveDate::from_ymd_opt(2027, 5, 26).unwrap()),
            "26/05/2027"
        );
        assert!(libelle_mode("doublon").starts_with("Doublon"));
        assert_eq!(
            libelle_statut_formation("prive_contrat"),
            "Privé sous contrat"
        );
        assert_eq!(libelle_statut_formation("x"), "x");
    }
}
