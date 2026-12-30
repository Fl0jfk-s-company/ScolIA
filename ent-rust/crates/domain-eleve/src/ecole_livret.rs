//! Socle 50, lot E50-3 : livret scolaire du premier degré, règles pures.

use crate::ecole::cycle_niveau;

/// `BF` : bilan de fin de cycle (GS, CE2) ou de sortie de l'école (CM2), remis à la famille comme les autres périodes.
pub const PERIODES: [&str; 6] = ["T1", "T2", "T3", "S1", "S2", "BF"];
pub const MAITRISES: [&str; 4] = [
    "non_atteints",
    "partiellement_atteints",
    "atteints",
    "depasses",
];
pub const APPRECIATION_MAX: usize = 600;

pub fn periode_connue(p: &str) -> bool {
    PERIODES.contains(&p)
}
pub fn maitrise_connue(m: &str) -> bool {
    MAITRISES.contains(&m)
}

/// Domaines suivis par cycle : cycle 1 (langage, EPS, arts, premiers outils mathématiques, explorer le monde),
/// cycles 2 et 3 (disciplines). Le cycle se déduit du niveau, jamais d'une saisie.
pub fn domaines_livret(cycle: u8) -> &'static [&'static str] {
    match cycle {
        1 => &[
            "langage",
            "eps",
            "arts",
            "mathematiques",
            "explorer_le_monde",
        ],
        2 | 3 => &[
            "francais",
            "mathematiques",
            "langues_vivantes",
            "eps",
            "arts",
            "emc",
            "sciences",
            "histoire_geographie",
            "numerique",
        ],
        _ => &[],
    }
}

/// Un domaine est-il suivi au cycle du niveau donné (code ENT : PS, CE1…) ?
pub fn domaine_du_niveau(niveau: &str, domaine: &str) -> bool {
    cycle_niveau(niveau).is_some_and(|c| domaines_livret(c).contains(&domaine))
}

/// Le livret d'une période peut-il être visé ? Il faut que tous les domaines d'un des cycles de la classe soient
/// positionnés : le niveau de l'élève n'étant pas enregistré, une classe à deux cycles (GS-CP) ne doit pas exiger
/// les deux.
pub fn livret_complet(niveaux: &[String], positionnes: &[&str]) -> bool {
    niveaux.iter().filter_map(|n| cycle_niveau(n)).any(|c| {
        let attendus = domaines_livret(c);
        !attendus.is_empty() && attendus.iter().all(|d| positionnes.contains(d))
    })
}

pub fn appreciation_valide(a: &str) -> bool {
    (1..=APPRECIATION_MAX).contains(&a.trim().chars().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visa_possible_sur_un_cycle_complet() {
        let gs_cp = vec!["GS".to_string(), "CP".to_string()];
        assert!(livret_complet(&gs_cp, domaines_livret(1)));
        assert!(livret_complet(&gs_cp, domaines_livret(2)));
        assert!(!livret_complet(&gs_cp, &["langage", "francais", "eps"]));
        assert!(!livret_complet(&["CE2".to_string()], domaines_livret(1)));
        assert!(!livret_complet(&[], domaines_livret(2)));
    }

    #[test]
    fn domaines_par_cycle() {
        assert!(domaine_du_niveau("GS", "langage"));
        assert!(!domaine_du_niveau("GS", "francais"));
        assert!(domaine_du_niveau("CE2", "francais"));
        assert!(!domaine_du_niveau("CE2", "langage"));
        assert!(domaine_du_niveau("CM2", "histoire_geographie"));
        assert!(!domaine_du_niveau("6EME", "francais"));
        assert!(periode_connue("T2") && periode_connue("BF") && !periode_connue("T4"));
        assert!(maitrise_connue("depasses") && !maitrise_connue("bien"));
        assert!(!appreciation_valide("  ") && appreciation_valide("Bon trimestre."));
    }
}
