//! Socle 50, lot E50-2 : cahier journal du premier degré, règles pures.

/// Domaines d'apprentissage (codes stables ; libellés côté interface). Cycle 1 : langage, activité physique (`eps`),
/// arts, premiers outils mathématiques (`mathematiques`), explorer le monde ; cycles 2 et 3 : disciplines.
pub const DOMAINES: [&str; 13] = [
    "langage",
    "francais",
    "mathematiques",
    "langues_vivantes",
    "eps",
    "arts",
    "emc",
    "sciences",
    "histoire_geographie",
    "explorer_le_monde",
    "numerique",
    "vie_de_classe",
    "autre",
];

pub const CONTENU_MAX: usize = 2000;
pub const ENTREES_MAX: usize = 40;

pub fn domaine_connu(d: &str) -> bool {
    DOMAINES.contains(&d)
}

/// Contenu d'une entrée : 1 à 2000 caractères utiles.
pub fn contenu_valide(c: &str) -> bool {
    let n = c.trim().chars().count();
    (1..=CONTENU_MAX).contains(&n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domaines_et_contenu() {
        assert!(domaine_connu("mathematiques"));
        assert!(!domaine_connu("maths"));
        assert!(contenu_valide("  Dictée préparée  "));
        assert!(!contenu_valide("   "));
        assert!(!contenu_valide(&"x".repeat(2001)));
        assert!(contenu_valide(&"x".repeat(2000)));
    }
}
