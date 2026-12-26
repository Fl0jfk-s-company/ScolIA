//! Logique d'écran pure.

use chrono::NaiveDate;

/// Secret d'un lien reçu par courriel, lu dans le fragment `#lien=…` de l'adresse.
pub fn lien_du_fragment(fragment: &str) -> Option<String> {
    fragment
        .trim_start_matches('#')
        .strip_prefix("lien=")
        .filter(|j| !j.is_empty() && j.len() <= 256 && j.chars().all(|c| c.is_ascii_hexdigit()))
        .map(str::to_string)
}

pub fn jour_saisi(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

pub fn nombre_saisi(s: &str, defaut: i32) -> i32 {
    s.trim().parse().unwrap_or(defaut)
}

/// « a@x.fr, b@y.fr » → liste.
pub fn adresses_saisies(s: &str) -> Vec<String> {
    s.split([',', ';', '\n'])
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_string)
        .collect()
}

/// « Collège:30, Lycée:20 » → (cycle, places).
pub fn cycles_saisis(s: &str) -> Vec<(String, i32)> {
    s.split([',', ';', '\n'])
        .filter_map(|p| {
            let (c, n) = p.rsplit_once(':')?;
            let c = c.trim();
            let n = n.trim().parse().ok()?;
            (!c.is_empty()).then(|| (c.to_string(), n))
        })
        .collect()
}

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "confirme" => "Confirmé",
        "a_replanifier" => "À replanifier",
        "annule" => "Annulé",
        "honore" => "Venu",
        "non_venu" => "Non venu",
        "inscrit" => "Inscrit",
        "venu" => "Présent",
        "brouillon" => "Brouillon",
        "ouverte" => "Ouverte",
        "close" => "Close",
        "archivee" => "Archivée",
        _ => "Autre",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisies() {
        assert_eq!(lien_du_fragment("#lien=ab12"), Some("ab12".into()));
        assert_eq!(lien_du_fragment("#lien=<x>"), None);
        assert_eq!(
            adresses_saisies("a@x.fr, ;b@y.fr"),
            vec!["a@x.fr", "b@y.fr"]
        );
        assert_eq!(
            cycles_saisis("Collège:30, sans, Lycée : 2"),
            vec![("Collège".to_string(), 30), ("Lycée".to_string(), 2)]
        );
    }
}
