//! Libellés d'affichage des situations sanitaires : sans Leptos ni réseau, aucune règle métier.

pub const NATURES: [(&str, &str); 5] = [
    ("epidemie", "Épidémie"),
    ("cas_grave", "Cas grave"),
    ("canicule", "Canicule"),
    ("intoxication_alimentaire", "Intoxication alimentaire"),
    ("autre", "Autre"),
];
pub const NIVEAUX: [(&str, &str); 3] =
    [("leger", "Léger"), ("modere", "Modéré"), ("grave", "Grave")];
pub const CAUSES: [(&str, &str); 12] = [
    ("gale", "Gale"),
    ("pediculose", "Pédiculose"),
    ("varicelle", "Varicelle"),
    ("coqueluche", "Coqueluche"),
    ("meningite", "Méningite"),
    ("gastro_enterite", "Gastro-entérite"),
    ("rougeole", "Rougeole"),
    ("scarlatine", "Scarlatine"),
    ("impetigo", "Impétigo"),
    ("teigne", "Teigne"),
    ("grippe", "Grippe"),
    ("autre", "Autre"),
];
pub const STATUTS_VACCIN: [(&str, &str); 3] = [
    ("conforme", "Conforme"),
    ("provisoire", "Admission provisoire"),
    ("non_conforme", "Non conforme"),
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

pub fn libelle_alerte(code: &str) -> &'static str {
    match code {
        "echue" => "Échéance dépassée",
        "proche" => "Échéance proche",
        "non_conforme" => "Non conforme",
        _ => "À vérifier",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_codes_ont_un_libelle() {
        assert_eq!(libelle(&CAUSES, "gale"), "Gale");
        assert_eq!(libelle(&NATURES, "inconnue"), "inconnue");
        assert_eq!(libelle_alerte("proche"), "Échéance proche");
    }
}
