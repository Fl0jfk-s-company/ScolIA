//! Libellés et saisies de l'écran de conservation : sans Leptos ni réseau, aucune règle métier.

use ent_web_api::LigneEchue;

pub const MOTIFS_GEL: [(&str, &str); 5] = [
    ("contentieux", "Contentieux"),
    ("enquete", "Enquête"),
    ("deces", "Décès"),
    ("demande_famille", "Demande de la famille"),
    ("autre", "Autre"),
];
pub const DESTINATAIRES: [(&str, &str); 2] = [
    ("famille", "Remis à la famille"),
    ("infirmiere", "Infirmière du nouvel établissement"),
];

pub fn libelle(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub fn options(table: &[(&str, &str)]) -> Vec<(String, String)> {
    table
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn texte_duree(mois: Option<i32>) -> String {
    match mois {
        None => "non fixée : rien n'est proposé à la destruction".to_string(),
        Some(m) => format!("{m} mois"),
    }
}

/// Saisie d'une durée : vide = aucune ; `None` si la saisie n'est pas un nombre.
pub fn lire_duree(saisie: &str) -> Option<Option<i32>> {
    let s = saisie.trim();
    if s.is_empty() {
        return Some(None);
    }
    s.parse().ok().map(Some)
}

pub fn texte_ligne(l: &LigneEchue) -> String {
    let qui = if l.eleve_id.is_none() {
        "Sans élève".to_string()
    } else {
        format!("{} {}", l.prenom, l.nom)
    };
    format!("{qui} · {} · {} enregistrement(s)", l.libelle, l.nb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_duree_se_lit_et_se_dit() {
        assert_eq!(lire_duree(" "), Some(None));
        assert_eq!(lire_duree("12"), Some(Some(12)));
        assert_eq!(lire_duree("un an"), None);
        assert_eq!(texte_duree(Some(0)), "0 mois");
        assert_eq!(libelle(&MOTIFS_GEL, "deces"), "Décès");
    }
}
