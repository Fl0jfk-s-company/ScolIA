//! Répartition des heures supplémentaires et complémentaires par tranche de majoration (socle 49, RH12c).
//!
//! Fonctions pures, entiers seulement. **Aucun taux ici** : le taux de chaque tranche est lu au référentiel (`majoration_hs`,
//! `majoration_hc`, R-RH53) ; ce module ne fait que couper les heures en tranches.
//!
//! * Heures supplémentaires : tranche 1 = les 8 premières heures supplémentaires **de chaque semaine**, tranche 2 = le reste.
//!   La taille de la tranche 1 est `TRANCHE_HS_CENTIEMES` (art. L3121-36 : 36e à 43e heure), une règle de structure du calcul,
//!   pas un taux.
//! * Heures complémentaires : tranche 1 = jusqu'à une part (`plafond_hc_legal`, 10 %) des heures du contrat sur le mois,
//!   tranche 2 = au-delà.

use crate::montant::rapport;

/// Huit heures, en centièmes d'heure.
pub const TRANCHE_HS_CENTIEMES: i64 = 800;

/// Heures supplémentaires de chaque semaine (centièmes) → (tranche 1, tranche 2). Une semaine négative ou nulle compte pour zéro.
pub fn repartir_hs_hebdo(semaines: &[i64]) -> (i64, i64) {
    semaines.iter().map(|s| (*s).max(0)).fold((0, 0), |(a, b), s| {
        let t1 = s.min(TRANCHE_HS_CENTIEMES);
        (a + t1, b + (s - t1))
    })
}

/// Heures complémentaires du mois (centièmes) → (tranche 1, tranche 2) ; `plafond_pm` : part des heures du contrat, 1 000 000 = 100 %.
pub fn repartir_hc(total: i64, contrat_centiemes: i64, plafond_pm: i64) -> (i64, i64) {
    let total = total.max(0);
    let limite = rapport(contrat_centiemes.max(0), plafond_pm.max(0), 1_000_000);
    let t1 = total.min(limite);
    (t1, total - t1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hs_huit_premieres_heures_par_semaine() {
        // 10 h une semaine, 5 h la suivante : 8 + 5 en tranche 1, 2 en tranche 2.
        assert_eq!(repartir_hs_hebdo(&[1000, 500]), (1300, 200));
        assert_eq!(repartir_hs_hebdo(&[]), (0, 0));
        assert_eq!(repartir_hs_hebdo(&[800]), (800, 0));
        assert_eq!(repartir_hs_hebdo(&[-50, 0]), (0, 0));
    }

    #[test]
    fn hc_dixieme_du_contrat() {
        // Contrat de 100 h par mois, plafond 10 % : 10 h en tranche 1.
        assert_eq!(repartir_hc(1500, 10_000, 100_000), (1000, 500));
        assert_eq!(repartir_hc(400, 10_000, 100_000), (400, 0));
        assert_eq!(repartir_hc(0, 10_000, 100_000), (0, 0));
        assert_eq!(repartir_hc(300, 10_000, 0), (0, 300));
    }
}
