//! Logique d'écran pure.

pub fn libelle_statut_offre(s: &str) -> &'static str {
    match s {
        "brouillon" => "Brouillon",
        "publie" => "Publiée",
        "archive" => "Archivée",
        _ => "Autre",
    }
}

pub fn libelle_statut_inscription(s: &str) -> &'static str {
    match s {
        "soumise" => "À valider",
        "validee" => "Validée",
        "refusee" => "Refusée",
        "annulee" => "Annulée",
        _ => "Autre",
    }
}

pub fn libelle_paiement(s: &str) -> &'static str {
    match s {
        "attente" => "Paiement en attente",
        "regle" => "Réglé",
        "exonere" => "Exonéré",
        "rembourse" => "Remboursé",
        _ => "Autre",
    }
}

/// Une saisie par ligne, lignes vides retirées.
pub fn lignes(texte: &str) -> Vec<String> {
    texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn saisie_par_lignes() {
        assert_eq!(
            super::lignes(" Régime ? \n\nTaille ?"),
            vec!["Régime ?", "Taille ?"]
        );
    }
}
