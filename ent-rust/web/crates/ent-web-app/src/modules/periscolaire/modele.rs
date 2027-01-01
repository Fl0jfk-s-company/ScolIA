//! Logique d'écran pure du périscolaire et des transports (socle 43, lots P0 et T0) : libellés, tons, lecture des
//! saisies. Aucune règle métier : le serveur décide (places, liste d'attente, autorisation, chevauchement…).

use chrono::{NaiveDate, NaiveTime};
use ent_types::periscolaire::{ActiviteDto, InscriptionDto, SeanceDto};
use ent_web_ui::TonEtat;
use serde_json::{json, Value};
use uuid::Uuid;

pub const NATURES: [(&str, &str); 7] = [
    ("club", "Club"),
    ("association_sportive", "Association sportive"),
    ("etude", "Étude"),
    ("garderie", "Garderie"),
    ("atelier", "Atelier"),
    ("accompagnement", "Accompagnement"),
    ("autre", "Autre"),
];

pub const MOTIFS_RETRAIT: [(&str, &str); 6] = [
    ("famille", "Demande de la famille"),
    ("eleve", "Demande de l'élève"),
    ("etablissement", "Décision de l'établissement"),
    ("fin_activite", "Fin de l'activité"),
    ("autre", "Autre"),
    ("exclusion", "Exclusion (décision écrite)"),
];

pub const MOTIFS_SEANCE: [(&str, &str); 5] = [
    ("absence_animateur", "Absence de l'animateur"),
    ("fermeture", "Fermeture"),
    ("meteo", "Météo"),
    ("effectif", "Effectif insuffisant"),
    ("autre", "Autre"),
];

pub const ORGANISATEURS: [(&str, &str); 5] = [
    ("region", "Région"),
    ("departement", "Département"),
    ("commune", "Commune"),
    ("etablissement", "Établissement"),
    ("autre", "Autre"),
];

pub const JOURS: [(i16, &str); 7] = [
    (1, "Lundi"),
    (2, "Mardi"),
    (3, "Mercredi"),
    (4, "Jeudi"),
    (5, "Vendredi"),
    (6, "Samedi"),
    (7, "Dimanche"),
];

fn cherche(
    table: &[(&'static str, &'static str)],
    code: &str,
    defaut: &'static str,
) -> &'static str {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or(defaut)
}

pub fn libelle_nature(code: &str) -> &'static str {
    cherche(&NATURES, code, "Activité")
}

pub fn libelle_organisateur(code: &str) -> &'static str {
    cherche(&ORGANISATEURS, code, "Autre")
}

pub fn libelle_motif_seance(code: &str) -> &'static str {
    cherche(&MOTIFS_SEANCE, code, "Motif inconnu")
}

pub fn libelle_jour(n: i16) -> &'static str {
    JOURS
        .iter()
        .find(|(j, _)| *j == n)
        .map(|(_, l)| *l)
        .unwrap_or("?")
}

/// « Lundi, mardi » : jours dans l'ordre de la semaine.
pub fn libelle_jours(jours: &[i16]) -> String {
    let mut v: Vec<i16> = jours.to_vec();
    v.sort_unstable();
    v.dedup();
    let mots: Vec<String> = v.iter().map(|j| libelle_jour(*j).to_lowercase()).collect();
    let mut s = mots.join(", ");
    if let Some(p) = s.get_mut(0..1) {
        p.make_ascii_uppercase();
    }
    s
}

pub fn libelle_etat_activite(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "Brouillon",
        "ouverte" => "Inscriptions ouvertes",
        "close" => "Close",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn ton_etat_activite(etat: &str) -> TonEtat {
    match etat {
        "ouverte" => TonEtat::Ok,
        "brouillon" => TonEtat::Neutre,
        "annulee" => TonEtat::Mal,
        _ => TonEtat::Info,
    }
}

/// Transitions que l'écran propose (le serveur reste juge) : (code, libellé du bouton).
pub fn transitions_proposees(etat: &str) -> Vec<(&'static str, &'static str)> {
    match etat {
        "brouillon" => vec![
            ("ouverte", "Ouvrir les inscriptions"),
            ("annulee", "Annuler l'activité"),
        ],
        "ouverte" => vec![
            ("close", "Clore les inscriptions"),
            ("annulee", "Annuler l'activité"),
        ],
        "close" => vec![("ouverte", "Rouvrir les inscriptions")],
        _ => Vec::new(),
    }
}

pub fn libelle_etat_inscription(etat: &str) -> &'static str {
    match etat {
        "inscrit" => "Inscrit",
        "attente" => "Liste d'attente",
        "attente_autorisation" => "En attente d'autorisation",
        "proposee" => "Place proposée",
        "retire" => "Retiré",
        _ => "État inconnu",
    }
}

pub fn ton_etat_inscription(etat: &str) -> TonEtat {
    match etat {
        "inscrit" => TonEtat::Ok,
        "attente" | "attente_autorisation" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// « 12 inscrits sur 20 (3 en attente) » ; sans limite : « 12 inscrits ».
pub fn phrase_effectif(a: &ActiviteDto) -> String {
    let inscrits = if a.inscrits > 1 {
        format!("{} inscrits", a.inscrits)
    } else {
        format!("{} inscrit", a.inscrits)
    };
    let mut s = match a.places {
        Some(p) => format!("{inscrits} sur {p}"),
        None => inscrits,
    };
    if a.en_attente > 0 {
        s.push_str(&format!(" ({} en attente)", a.en_attente));
    }
    s
}

pub fn heure(h: NaiveTime) -> String {
    h.format("%H:%M").to_string()
}

pub fn phrase_horaire(a: &ActiviteDto) -> String {
    format!(
        "{}, de {} à {}",
        libelle_jours(&a.jours),
        heure(a.heure_debut),
        heure(a.heure_fin)
    )
}

pub fn libelle_tarif(centimes: Option<i32>) -> String {
    match centimes {
        None => "Gratuit".to_string(),
        Some(c) => format!("{},{:02} €", c / 100, c % 100),
    }
}

/// Inscriptions encore actives, puis retirées en dernier.
pub fn trier_inscriptions(mut l: Vec<InscriptionDto>) -> Vec<InscriptionDto> {
    let rang = |i: &InscriptionDto| match i.etat.as_str() {
        "inscrit" => 0,
        "attente_autorisation" => 1,
        "attente" | "proposee" => 2,
        _ => 3,
    };
    l.sort_by_key(|i| (rang(i), i.rang_attente.unwrap_or(0)));
    l
}

pub fn libelle_etat_seance(s: &SeanceDto) -> String {
    match s.etat.as_str() {
        "prevue" => "Prévue".to_string(),
        "tenue" => "Appel fait".to_string(),
        "annulee" => format!(
            "Annulée ({})",
            libelle_motif_seance(s.annulation_motif.as_deref().unwrap_or(""))
        ),
        _ => "État inconnu".to_string(),
    }
}

pub fn libelle_statut_presence(code: &str) -> &'static str {
    match code {
        "present" => "Présent",
        "absent" => "Absent",
        "excuse" => "Excusé",
        _ => "?",
    }
}

/// Explication d'un refus d'import (codes fermés du serveur).
pub fn libelle_refus_import(code: &str) -> &'static str {
    match code {
        "ligne_inconnue" => "Ligne de transport inconnue",
        "eleve_inconnu" => "Élève inconnu dans cet établissement",
        "arret_inconnu" => "Arrêt inconnu sur cette ligne",
        "chevauchement" => "L'élève a déjà un abonnement sur cette ligne à ces dates",
        "dates" => "Dates invalides",
        _ => "Refusée",
    }
}

pub fn lire_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

fn lire_heure(s: &str) -> Result<Option<NaiveTime>, ()> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    NaiveTime::parse_from_str(s, "%H:%M")
        .map(Some)
        .map_err(|_| ())
}

/// Saisie d'une activité ; erreur = message pour l'utilisateur.
#[allow(clippy::too_many_arguments)]
pub fn corps_activite(
    code: &str,
    libelle: &str,
    nature: &str,
    places: &str,
    jours: &[i16],
    debut: &str,
    fin: &str,
    du: &str,
    au: &str,
    tarif_euros: &str,
) -> Result<Value, String> {
    if code.trim().is_empty() || libelle.trim().is_empty() {
        return Err("Le code et le libellé sont obligatoires.".into());
    }
    if jours.is_empty() {
        return Err("Choisissez au moins un jour.".into());
    }
    let h1 = lire_heure(debut)
        .ok()
        .flatten()
        .ok_or("Heure de début invalide (HH:MM).")?;
    let h2 = lire_heure(fin)
        .ok()
        .flatten()
        .ok_or("Heure de fin invalide (HH:MM).")?;
    if h2 <= h1 {
        return Err("La fin doit suivre le début.".into());
    }
    let (d, a) = (
        lire_date(du).ok_or("Date de début invalide.")?,
        lire_date(au).ok_or("Date de fin invalide.")?,
    );
    if a < d {
        return Err("La période se termine avant son début.".into());
    }
    let places = match places.trim() {
        "" => None,
        p => Some(
            p.parse::<i16>()
                .ok()
                .filter(|n| (1..=500).contains(n))
                .ok_or("Nombre de places entre 1 et 500.")?,
        ),
    };
    let tarif = match tarif_euros.trim() {
        "" => None,
        t => Some(centimes(t).ok_or("Tarif invalide (par exemple 12,50).")?),
    };
    let mut j = jours.to_vec();
    j.sort_unstable();
    Ok(json!({
        "code": code.trim(), "libelle": libelle.trim(), "nature": nature, "places": places, "jours": j,
        "heure_debut": h1.format("%H:%M:%S").to_string(), "heure_fin": h2.format("%H:%M:%S").to_string(),
        "du": d, "au": a, "tarif_centimes": tarif,
    }))
}

/// « 12,50 » ou « 12.5 » en centimes.
pub fn centimes(s: &str) -> Option<i32> {
    let s = s.trim().replace(',', ".");
    let (e, c) = match s.split_once('.') {
        Some((e, c)) => (e, c),
        None => (s.as_str(), ""),
    };
    if e.is_empty()
        || c.len() > 2
        || !e.chars().all(|x| x.is_ascii_digit())
        || !c.chars().all(|x| x.is_ascii_digit())
    {
        return None;
    }
    let c = format!("{c:0<2}");
    Some(
        e.parse::<i32>()
            .ok()?
            .checked_mul(100)?
            .checked_add(c.parse().ok()?)?,
    )
    .filter(|n| *n <= 1_000_000)
}

/// Une ligne par arrêt : « Libellé ; 07:30 ; 17:40 » (heures facultatives). L'ordre est celui des lignes.
pub fn arrets_depuis_texte(texte: &str) -> Result<Vec<Value>, String> {
    let mut v = Vec::new();
    for (i, l) in texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .enumerate()
    {
        let mut p = l.split(';');
        let libelle = p.next().unwrap_or("").trim();
        if libelle.is_empty() {
            return Err(format!("Arrêt {} : libellé manquant.", i + 1));
        }
        let matin = lire_heure(p.next().unwrap_or(""))
            .map_err(|_| format!("Arrêt {} : heure du matin invalide (HH:MM).", i + 1))?;
        let soir = lire_heure(p.next().unwrap_or(""))
            .map_err(|_| format!("Arrêt {} : heure du soir invalide (HH:MM).", i + 1))?;
        v.push(json!({
            "ordre": (i + 1) as i16, "libelle": libelle,
            "heure_matin": matin.map(|h| h.format("%H:%M:%S").to_string()),
            "heure_soir": soir.map(|h| h.format("%H:%M:%S").to_string()),
        }));
    }
    if v.len() < 2 {
        return Err("Une ligne a au moins deux arrêts (un par ligne de texte).".into());
    }
    Ok(v)
}

/// Import : « code_ligne ; identifiant_élève ; ordre_montée ; ordre_descente ; début ; fin » (fin facultative).
pub fn lignes_import_depuis_texte(texte: &str) -> Result<Vec<Value>, String> {
    let mut v = Vec::new();
    for (i, l) in texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .enumerate()
    {
        let p: Vec<&str> = l.split(';').map(str::trim).collect();
        if p.len() < 5 {
            return Err(format!("Ligne {} : cinq champs au moins attendus.", i + 1));
        }
        let eleve = Uuid::parse_str(p[1])
            .map_err(|_| format!("Ligne {} : identifiant d'élève invalide.", i + 1))?;
        let m: i16 = p[2]
            .parse()
            .map_err(|_| format!("Ligne {} : ordre de montée invalide.", i + 1))?;
        let d: i16 = p[3]
            .parse()
            .map_err(|_| format!("Ligne {} : ordre de descente invalide.", i + 1))?;
        let du =
            lire_date(p[4]).ok_or_else(|| format!("Ligne {} : date de début invalide.", i + 1))?;
        let au = match p.get(5).copied().unwrap_or("") {
            "" => None,
            s => Some(
                lire_date(s).ok_or_else(|| format!("Ligne {} : date de fin invalide.", i + 1))?,
            ),
        };
        v.push(json!({ "ligne_code": p[0], "eleve_id": eleve, "ordre_montee": m, "ordre_descente": d, "du": du, "au": au }));
    }
    if v.is_empty() {
        return Err("Rien à importer.".into());
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activite(inscrits: i64, places: Option<i16>, attente: i64) -> ActiviteDto {
        ActiviteDto {
            id: Uuid::nil(),
            code: "c".into(),
            libelle: "Club".into(),
            nature: "club".into(),
            site_id: None,
            responsable_agent_id: None,
            places,
            inscrits,
            en_attente: attente,
            places_restantes: None,
            jours: vec![3, 1],
            heure_debut: NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            heure_fin: NaiveTime::from_hms_opt(18, 30, 0).unwrap(),
            du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            au: NaiveDate::from_ymd_opt(2027, 6, 1).unwrap(),
            tarif_centimes: Some(1250),
            etat: "ouverte".into(),
        }
    }

    #[test]
    fn effectif_horaire_et_tarif() {
        assert_eq!(
            phrase_effectif(&activite(12, Some(20), 3)),
            "12 inscrits sur 20 (3 en attente)"
        );
        assert_eq!(phrase_effectif(&activite(1, None, 0)), "1 inscrit");
        assert_eq!(
            phrase_horaire(&activite(0, None, 0)),
            "Lundi, mercredi, de 17:00 à 18:30"
        );
        assert_eq!(libelle_tarif(Some(1250)), "12,50 €");
        assert_eq!(libelle_tarif(Some(5)), "0,05 €");
        assert_eq!(libelle_tarif(None), "Gratuit");
    }

    #[test]
    fn centimes_accepte_virgule_et_point() {
        assert_eq!(centimes("12,50"), Some(1250));
        assert_eq!(centimes("12.5"), Some(1250));
        assert_eq!(centimes("7"), Some(700));
        assert_eq!(centimes("1,234"), None);
        assert_eq!(centimes("-3"), None);
        assert_eq!(centimes(""), None);
    }

    #[test]
    fn transitions_selon_l_etat() {
        assert_eq!(transitions_proposees("brouillon")[0].0, "ouverte");
        assert!(transitions_proposees("annulee").is_empty());
        assert!(transitions_proposees("close")
            .iter()
            .any(|(c, _)| *c == "ouverte"));
    }

    #[test]
    fn formulaire_activite_valide_et_refus() {
        let ok = corps_activite(
            "club_1",
            "Échecs",
            "club",
            "",
            &[3, 1],
            "17:00",
            "18:00",
            "2026-09-01",
            "2027-06-01",
            "12,50",
        )
        .unwrap();
        assert_eq!(ok["jours"], json!([1, 3]));
        assert_eq!(ok["tarif_centimes"], json!(1250));
        assert!(ok["places"].is_null());
        let err = |j: &[i16], d: &str, f: &str, p: &str| {
            corps_activite("c", "L", "club", p, j, d, f, "2026-09-01", "2027-06-01", "")
                .unwrap_err()
        };
        assert!(err(&[], "17:00", "18:00", "").contains("jour"));
        assert!(err(&[1], "18:00", "17:00", "").contains("fin"));
        assert!(err(&[1], "17h", "18:00", "").contains("début"));
        assert!(err(&[1], "17:00", "18:00", "0").contains("places"));
    }

    #[test]
    fn arrets_et_import_depuis_texte() {
        let a = arrets_depuis_texte("Mairie;07:30;17:40\nGare;07:45\n\nCollège").unwrap();
        assert_eq!(a.len(), 3);
        assert_eq!(a[1]["ordre"], json!(2));
        assert!(a[1]["heure_soir"].is_null());
        assert!(arrets_depuis_texte("Seul").is_err());
        assert!(arrets_depuis_texte("A;7h\nB")
            .unwrap_err()
            .contains("matin"));
        let e = Uuid::from_u128(7);
        let l = lignes_import_depuis_texte(&format!(
            "l12;{e};1;3;2026-09-01;\nl12;{e};2;3;2026-09-01;2027-06-30"
        ))
        .unwrap();
        assert_eq!(l.len(), 2);
        assert!(l[0]["au"].is_null());
        assert!(lignes_import_depuis_texte("l12;pas-un-uuid;1;3;2026-09-01")
            .unwrap_err()
            .contains("élève"));
        assert!(lignes_import_depuis_texte("  ").is_err());
    }

    #[test]
    fn inscriptions_triees_actives_d_abord() {
        let i = |etat: &str, rang: Option<i32>| InscriptionDto {
            id: Uuid::from_u128(1),
            activite_id: Uuid::nil(),
            eleve_id: Uuid::from_u128(2),
            etat: etat.into(),
            rang_attente: rang,
            autorisee_le: None,
            promue: vec![],
            eleve_libelle: String::new(),
        };
        let t = trier_inscriptions(vec![
            i("retire", None),
            i("attente", Some(2)),
            i("attente", Some(1)),
            i("inscrit", None),
        ]);
        let e: Vec<_> = t
            .iter()
            .map(|x| (x.etat.as_str(), x.rang_attente))
            .collect();
        assert_eq!(
            e,
            vec![
                ("inscrit", None),
                ("attente", Some(1)),
                ("attente", Some(2)),
                ("retire", None)
            ]
        );
    }

    #[test]
    fn libelles_de_seance_et_refus() {
        let s = SeanceDto {
            id: Uuid::nil(),
            activite_id: Uuid::nil(),
            jour: NaiveDate::from_ymd_opt(2026, 9, 2).unwrap(),
            etat: "annulee".into(),
            annulation_motif: Some("meteo".into()),
            suppleant_agent_id: None,
        };
        assert_eq!(libelle_etat_seance(&s), "Annulée (Météo)");
        assert_eq!(
            libelle_refus_import("chevauchement"),
            "L'élève a déjà un abonnement sur cette ligne à ces dates"
        );
        assert_eq!(libelle_refus_import("zzz"), "Refusée");
    }
}
