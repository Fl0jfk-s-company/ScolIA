//! Logique d'écran de l'ouverture en urgence : motifs proposés (liste fermée du serveur) et forme de la saisie.

pub const MOTIFS: [(&str, &str); 6] = [
    ("malaise", "Malaise"),
    ("blessure", "Blessure"),
    ("crise", "Crise"),
    ("evacuation", "Évacuation"),
    ("recherche_famille", "Recherche de la famille"),
    ("autre_urgence", "Autre urgence"),
];

/// Choix de motif, avec une première ligne vide : rien n'est présélectionné.
pub fn options_motifs() -> Vec<(String, String)> {
    std::iter::once((String::new(), "—".to_string()))
        .chain(
            MOTIFS
                .iter()
                .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
        )
        .collect()
}

pub fn motif_choisi(motif: &str) -> Result<&str, &'static str> {
    if MOTIFS.iter().any(|(c, _)| *c == motif) {
        Ok(motif)
    } else {
        Err("Choisissez le motif de l'urgence.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_motif_est_obligatoire_et_ferme() {
        assert!(motif_choisi("").is_err());
        assert!(motif_choisi("curiosite").is_err());
        assert_eq!(motif_choisi("crise"), Ok("crise"));
        assert_eq!(options_motifs().len(), 7);
    }
}
