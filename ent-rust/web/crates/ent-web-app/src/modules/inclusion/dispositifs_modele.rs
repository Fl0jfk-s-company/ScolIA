//! Logique pure des écrans PPRE, tutorat et dispositifs : libellés et listes proposées.

pub const COMPETENCES: [&str; 4] = [
    "comprehension_orale",
    "expression_orale",
    "comprehension_ecrite",
    "expression_ecrite",
];

fn paires(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, v)| (c.to_string(), v.to_string()))
        .collect()
}

pub fn options_bilans_objectif() -> Vec<(String, String)> {
    paires(&[
        ("atteint", "Atteint"),
        ("en_progres", "En progrès"),
        ("non_atteint", "Pas encore atteint"),
    ])
}

pub fn libelle_bilan_objectif(b: &str) -> &'static str {
    match b {
        "atteint" => "Atteint",
        "en_progres" => "En progrès",
        "non_atteint" => "Pas encore atteint",
        _ => "—",
    }
}

pub fn options_natures_dispositif() -> Vec<(String, String)> {
    paires(&[("ulis", "ULIS"), ("upe2a", "UPE2A"), ("segpa", "SEGPA")])
}

pub fn libelle_nature_dispositif(n: &str) -> &'static str {
    match n {
        "ulis" => "ULIS",
        "upe2a" => "UPE2A",
        "segpa" => "SEGPA",
        _ => "Dispositif",
    }
}

pub fn libelle_competence(c: &str) -> &'static str {
    match c {
        "comprehension_orale" => "Comprendre à l'oral",
        "expression_orale" => "S'exprimer à l'oral",
        "comprehension_ecrite" => "Comprendre l'écrit",
        "expression_ecrite" => "Écrire",
        _ => "—",
    }
}

pub fn options_niveaux() -> Vec<(String, String)> {
    paires(&[
        ("", "Non évalué"),
        ("pre_a1", "Pré-A1"),
        ("a1", "A1"),
        ("a2", "A2"),
        ("b1", "B1"),
        ("b2", "B2"),
        ("c1", "C1"),
    ])
}

pub fn libelle_niveau(n: &str) -> String {
    if n == "pre_a1" {
        "Pré-A1".to_string()
    } else {
        n.to_uppercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_competence_a_un_libelle() {
        assert!(COMPETENCES.iter().all(|c| libelle_competence(c) != "—"));
        assert_eq!(libelle_niveau("pre_a1"), "Pré-A1");
        assert_eq!(libelle_niveau("b1"), "B1");
    }
}
