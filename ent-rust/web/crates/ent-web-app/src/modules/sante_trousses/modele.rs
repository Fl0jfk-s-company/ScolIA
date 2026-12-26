//! Libellés d'affichage des trousses et protocoles : sans Leptos ni réseau, aucune règle métier.

pub const NATURES_TROUSSE: [(&str, &str); 3] = [
    ("collective", "Trousse collective"),
    ("eleve", "Trousse d'un élève"),
    ("ppms", "Trousse PPMS"),
];
pub const ETATS_TROUSSE: [(&str, &str); 4] = [
    ("presente", "Présente"),
    ("sortie", "Sortie"),
    ("manquante", "Manquante"),
    ("retiree", "Retirée"),
];
pub const CONSERVATIONS: [(&str, &str); 2] =
    [("ambiante", "Température ambiante"), ("froid", "Au froid")];
pub const ELEMENTS: [(&str, &str); 13] = [
    ("compresses", "Compresses"),
    ("pansements", "Pansements"),
    ("bandes", "Bandes"),
    ("sparadrap", "Sparadrap"),
    ("gants", "Gants"),
    ("ciseaux", "Ciseaux"),
    ("pince_a_echardes", "Pince à échardes"),
    ("couverture_survie", "Couverture de survie"),
    ("antiseptique", "Antiseptique"),
    ("poche_froid", "Poche de froid"),
    ("thermometre", "Thermomètre"),
    ("savon", "Savon"),
    ("fiche_conduite", "Fiche de conduite à tenir"),
];
pub const THEMES: [(&str, &str); 9] = [
    ("malaise", "Malaise"),
    ("plaie", "Plaie"),
    ("chute", "Chute"),
    ("gene_respiratoire", "Gêne respiratoire"),
    ("reaction_alimentaire_grave", "Réaction alimentaire grave"),
    ("perte_de_connaissance", "Perte de connaissance"),
    ("brulure", "Brûlure"),
    ("saignement_de_nez", "Saignement de nez"),
    ("autre", "Autre"),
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

pub fn libelle_echeance(code: &str) -> Option<&'static str> {
    match code {
        "perimee" => Some("Périmée"),
        "a_renouveler" => Some("À renouveler"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seules_les_trousses_a_traiter_sont_signalees() {
        assert_eq!(libelle_echeance("perimee"), Some("Périmée"));
        assert_eq!(libelle_echeance("ok"), None);
        assert_eq!(libelle(&ELEMENTS, "gants"), "Gants");
    }
}
