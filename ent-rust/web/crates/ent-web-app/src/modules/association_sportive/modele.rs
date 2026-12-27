//! Logique d'écran pure de l'association sportive (socle 43, lot PS4) : libellés et lecture des saisies. Aucune règle
//! métier : le serveur décide (autorisation, aptitude, droits).

use ent_web_ui::TonEtat;

pub const CATEGORIES: [(&str, &str); 5] = [
    ("benjamins", "Benjamins"),
    ("minimes", "Minimes"),
    ("cadets", "Cadets"),
    ("juniors_seniors", "Juniors et seniors"),
    ("mixte", "Toutes catégories"),
];

pub const GENRES: [(&str, &str); 3] = [
    ("competition", "Compétition"),
    ("rencontre", "Rencontre"),
    ("entrainement", "Entraînement"),
];

pub const CADRES: [(&str, &str); 4] = [
    ("unss", "UNSS"),
    ("interne", "Interne"),
    ("amical", "Amical"),
    ("autre", "Autre"),
];

pub const NIVEAUX: [(&str, &str); 5] = [
    ("", "Aucun"),
    ("district", "District"),
    ("departemental", "Départemental"),
    ("academique", "Académique"),
    ("national", "National"),
];

pub const PRESENCES: [(&str, &str); 4] = [
    ("", "Non saisie"),
    ("present", "Présent"),
    ("absent", "Absent"),
    ("excuse", "Excusé"),
];

fn cherche<'a>(table: &[(&str, &'a str)], code: &str) -> &'a str {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Autre")
}

pub fn libelle_genre(c: &str) -> &'static str {
    cherche(&GENRES, c)
}

pub fn libelle_categorie(c: &str) -> &'static str {
    cherche(&CATEGORIES, c)
}

pub fn libelle_adhesion(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "valide" => ("Adhésion validée", TonEtat::Ok),
        "attente_autorisation" => ("Autorisation attendue", TonEtat::Avertissement),
        "retiree" => ("Adhésion retirée", TonEtat::Neutre),
        _ => ("Sans adhésion", TonEtat::Neutre),
    }
}

/// Aptitude : jamais de motif ; `apte` n'affiche rien.
pub fn libelle_aptitude(a: Option<&str>) -> Option<(&'static str, TonEtat)> {
    match a {
        Some("non_apte") => Some(("Ne pratique pas à cette date", TonEtat::Mal)),
        Some("adaptee") => Some(("Pratique adaptée", TonEtat::Avertissement)),
        _ => None,
    }
}

pub fn libelle_refus(code: &str) -> &'static str {
    match code {
        "non_membre" => "n'est pas dans l'équipe",
        "adhesion_non_valide" => "adhésion sans autorisation",
        "non_apte" => "ne pratique pas à cette date",
        "deja_convoque" => "déjà convoqué",
        _ => "refusé",
    }
}

pub fn libelle_reponse(r: Option<&str>) -> &'static str {
    match r {
        Some("confirme") => "Présence confirmée",
        Some("indisponible") => "Indisponible",
        _ => "Sans réponse",
    }
}

/// « 25 », « 25,50 » ou « 25.5 » en centimes ; vide : aucune cotisation.
pub fn centimes(saisie: &str) -> Result<Option<i32>, &'static str> {
    let t = saisie.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    let (e, d) = t.split_once('.').unwrap_or((t.as_str(), ""));
    let chiffres = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if e.is_empty() || e.len() > 4 || d.len() > 2 || !chiffres(e) || !chiffres(d) {
        return Err("Montant invalide.");
    }
    let euros: i32 = e.parse().map_err(|_| "Montant invalide.")?;
    let cts: i32 = format!("{d:0<2}")
        .parse()
        .map_err(|_| "Montant invalide.")?;
    Ok(Some(euros * 100 + cts))
}

pub fn euros(c: Option<i32>) -> String {
    match c {
        Some(c) => format!("{},{:02} €", c / 100, c % 100),
        None => "non fixée".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants() {
        assert_eq!(centimes(""), Ok(None));
        assert_eq!(centimes("25"), Ok(Some(2500)));
        assert_eq!(centimes("25,5"), Ok(Some(2550)));
        assert!(centimes("-3").is_err() && centimes("1,234").is_err() && centimes("abc").is_err());
        assert_eq!(euros(Some(2505)), "25,05 €");
    }

    #[test]
    fn aptitude_muette_si_apte() {
        assert!(libelle_aptitude(Some("apte")).is_none() && libelle_aptitude(None).is_none());
        assert!(libelle_aptitude(Some("non_apte")).is_some());
    }
}
