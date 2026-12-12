//! Présentation de l'orientation : textes, sans accès réseau (testés ci-dessous).

use chrono::NaiveDate;

pub const SECTIONS: [(&str, &str); 5] = [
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
