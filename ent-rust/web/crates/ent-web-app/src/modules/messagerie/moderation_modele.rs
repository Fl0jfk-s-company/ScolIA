//! Libellés de la protection et de la modération (M10) : logique d'écran pure.

pub const MOTIFS_RESTRICTION: [(&str, &str); 5] = [
    ("harcelement", "Harcèlement"),
    ("injures", "Injures"),
    ("volume_excessif", "Trop de messages"),
    ("menaces", "Menaces"),
    ("autre", "Autre"),
];

/// Motifs de gel et de levée d'un gel : le serveur n'accepte que ces codes.
pub const MOTIFS_GEL: [(&str, &str); 5] = [
    ("procedure", "Plainte ou procédure"),
    ("harcelement", "Harcèlement"),
    ("maltraitance", "Maltraitance"),
    ("signalement", "Suite à un signalement"),
    ("autre", "Autre"),
];
pub const MOTIFS_LEVEE_GEL: [(&str, &str); 3] = [
    ("procedure_close", "Procédure close"),
    ("decision_direction", "Décision de la direction"),
    ("erreur", "Gel posé par erreur"),
];

pub const MOTIFS_RETRAIT: [(&str, &str); 7] = [
    ("injure", "Injure"),
    ("menace", "Menace"),
    ("harcelement", "Harcèlement"),
    ("inapproprie", "Contenu inapproprié"),
    ("donnee_personnelle", "Donnée personnelle"),
    ("erreur_envoi", "Envoi par erreur"),
    ("autre", "Autre"),
];

pub const MODES_RESTRICTION: [(&str, &str); 2] = [
    ("boite_seulement", "Écrire aux services seulement"),
    ("lecture_seule", "Lire seulement, aucun envoi"),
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

pub fn libelle_motif_gel(code: &str) -> &'static str {
    match code {
        "harcelement" => "Harcèlement",
        "maltraitance" => "Maltraitance ou danger pour un enfant",
        "procedure" => "Procédure",
        "signalement" => "Signalement",
        _ => "Autre",
    }
}

pub fn libelle_nature_journal(code: &str) -> &'static str {
    match code {
        "supervision_ouverte" => "Supervision ouverte",
        "supervision_lue" => "Lecture sous supervision",
        "export_plainte" => "Export pour plainte",
        _ => "Accès",
    }
}

/// Le motif écrit d'une supervision ou d'un export fait au moins dix caractères.
pub fn motif_ecrit(saisie: &str) -> Result<String, &'static str> {
    let t = saisie.trim();
    if (10..=1000).contains(&t.chars().count()) {
        Ok(t.to_string())
    } else {
        Err("Écrivez le motif (10 à 1000 caractères).")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_motif_ecrit() {
        assert_eq!(
            libelle(&MODES_RESTRICTION, "lecture_seule"),
            "Lire seulement, aucun envoi"
        );
        assert_eq!(libelle(&MOTIFS_RETRAIT, "inconnu"), "inconnu");
        assert!(motif_ecrit("court").is_err());
        assert_eq!(
            motif_ecrit("  Plainte de la famille  ").unwrap(),
            "Plainte de la famille"
        );
    }
}
