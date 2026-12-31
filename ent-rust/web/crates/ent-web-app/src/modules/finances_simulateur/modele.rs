//! Saisies du simulateur : hausse appliquée et effectifs prévus.

use ent_types::finances_grilles::{Arrondi, ModeHausse};

/// `3,5` en pourcentage → 350 points de base ; `-20` en montant → -2000 centimes ; vide : aucune hausse.
pub fn lire_hausse(
    mode: &str,
    saisie: &str,
    arrondi: &str,
) -> Result<Option<(ModeHausse, i64, Arrondi)>, String> {
    let s = saisie.trim().replace(',', ".");
    if s.is_empty() {
        return Ok(None);
    }
    let v: f64 = s
        .parse()
        .map_err(|_| "Hausse : un nombre, par exemple 3,5.".to_string())?;
    if !v.is_finite() || v.abs() > 100_000.0 {
        return Err("Hausse hors limites.".into());
    }
    let mode = if mode == "montant" {
        ModeHausse::Montant
    } else {
        ModeHausse::Pourcentage
    };
    let arrondi = match arrondi {
        "euro" => Arrondi::Euro,
        "cinq_euros" => Arrondi::CinqEuros,
        _ => Arrondi::Aucun,
    };
    Ok(Some((mode, (v * 100.0).round() as i64, arrondi)))
}

/// Une ligne par effectif prévu : `niveau ; régime ; nombre`.
pub fn lire_effectifs(texte: &str) -> Result<Vec<(String, String, i32)>, String> {
    texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let parts: Vec<&str> = l.split(';').map(str::trim).collect();
            match parts.as_slice() {
                [n, r, e] if !n.is_empty() && !r.is_empty() => e
                    .parse::<i32>()
                    .ok()
                    .filter(|e| *e >= 0)
                    .map(|e| ((*n).to_string(), (*r).to_string(), e))
                    .ok_or_else(|| format!("Effectif invalide : « {l} ».")),
                _ => Err(format!(
                    "Ligne attendue « niveau ; régime ; nombre » : « {l} »."
                )),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hausse_et_effectifs() {
        assert_eq!(lire_hausse("pourcentage", "", "aucun").unwrap(), None);
        assert_eq!(
            lire_hausse("pourcentage", "3,5", "euro").unwrap(),
            Some((ModeHausse::Pourcentage, 350, Arrondi::Euro))
        );
        assert_eq!(
            lire_hausse("montant", "-20", "").unwrap(),
            Some((ModeHausse::Montant, -2000, Arrondi::Aucun))
        );
        assert!(lire_hausse("montant", "x", "").is_err());
        assert_eq!(
            lire_effectifs("6e ; externe ; 12\n\n").unwrap(),
            vec![("6e".into(), "externe".into(), 12)]
        );
        assert!(lire_effectifs("6e ; 12").is_err());
    }
}
