//! Logique d'écran des boîtes de service (sans Leptos ni réseau).

pub const STATUTS: [(&str, &str); 5] = [
    ("nouveau", "Nouveaux"),
    ("pris", "Pris en charge"),
    ("attente_famille", "En attente de la famille"),
    ("traite", "Traités"),
    ("transfere", "Transférés"),
];

/// Boîtes du catalogue proposées à la création (mêmes codes que le serveur).
pub const CATALOGUE: [(&str, &str); 8] = [
    ("vie_scolaire", "Vie scolaire"),
    ("secretariat", "Secrétariat"),
    ("direction", "Direction"),
    ("infirmerie", "Infirmerie"),
    ("psychologue", "Psychologue"),
    ("assistante_sociale", "Assistante sociale"),
    ("intendance", "Intendance"),
    ("orientation", "Orientation"),
];

pub fn libelle_statut(code: &str) -> &'static str {
    match code {
        "nouveau" => "Nouveau",
        "pris" => "Pris en charge",
        "attente_famille" => "En attente de la famille",
        "traite" => "Traité",
        "transfere" => "Transféré",
        _ => "Inconnu",
    }
}

/// Gestes proposés selon l'état : on ne reprend pas ce qui est déjà traité ou parti ailleurs.
pub fn gestes(statut: &str) -> &'static [(&'static str, &'static str)] {
    match statut {
        "nouveau" => &[
            ("prendre", "Prendre en charge"),
            ("traiter", "Marquer traité"),
        ],
        "pris" => &[
            ("attente-famille", "Attendre la famille"),
            ("traiter", "Marquer traité"),
        ],
        "attente_famille" => &[("prendre", "Reprendre"), ("traiter", "Marquer traité")],
        "traite" => &[("prendre", "Rouvrir")],
        _ => &[],
    }
}

/// Les boîtes de destination d'un transfert : toutes les autres, actives.
pub fn destinations<'a>(
    boites: impl Iterator<Item = (uuid::Uuid, &'a str, bool)>,
    courante: uuid::Uuid,
) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir une boîte…".to_string()))
        .chain(
            boites
                .filter(|(id, _, actif)| *actif && *id != courante)
                .map(|(id, l, _)| (id.to_string(), l.to_string())),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn les_gestes_suivent_l_etat_du_fil() {
        assert_eq!(gestes("nouveau")[0].0, "prendre");
        assert!(gestes("pris").iter().any(|g| g.0 == "attente-famille"));
        assert!(gestes("transfere").is_empty());
    }

    #[test]
    fn un_transfert_ne_propose_ni_la_boite_courante_ni_une_boite_fermee() {
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let l = destinations(
            [(a, "A", true), (b, "B", true), (c, "C", false)].into_iter(),
            a,
        );
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].1, "B");
    }
}
