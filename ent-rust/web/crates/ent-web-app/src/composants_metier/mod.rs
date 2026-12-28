//! Logique et composants métier partagés entre modules (règle : un module ne dépend
//! jamais d'un autre module).

pub mod absences;
pub mod avis_non_partis;
pub mod champs_fiche;
pub mod choix_enfant;
pub mod classes;
pub mod confirmation_detaillee;
pub mod contact_personne;
pub mod declaration;
pub mod fiche_secours;
pub mod lien_sorties_internes;
pub mod nom_eleve;
pub mod personnes_recuperation;
pub mod recherche_eleve;
pub mod recherche_personnel;
pub mod retrait_anniversaire;
pub mod sante;
pub mod seances;
pub mod tableau_vs;

/// Régime d'un élève tel qu'il se lit à l'écran, quel que soit le vocabulaire enregistré ; une valeur inconnue est
/// rendue telle quelle.
pub fn regime_lisible(regime: &str) -> String {
    match regime.trim().to_lowercase().as_str() {
        "externe" | "ext" => "externe",
        "demi_pensionnaire" | "demi_pension" | "demi-pension" | "dp" => "demi-pensionnaire",
        "interne" | "int" => "interne",
        "interne_externe" => "interne externé",
        _ => regime.trim(),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn le_regime_se_lit_sans_code() {
        assert_eq!(
            super::regime_lisible("demi_pensionnaire"),
            "demi-pensionnaire"
        );
        assert_eq!(super::regime_lisible("demi_pension"), "demi-pensionnaire");
        assert_eq!(super::regime_lisible("autre"), "autre");
    }
}
