//! Taxe sur les salaires (socle 49, RH19b). Fonction pure, entiers seulement ; aucun taux ni seuil dans le code (R-RH53) : ils
//! sont lus au référentiel par l'appelant. Hypothèse À CONFIRMER par l'expert paie : le barème s'applique à la rémunération annuelle
//! brute de chaque salarié, après application du coefficient d'assujettissement de l'employeur, et l'abattement des associations
//! se déduit de la taxe brute.

use crate::montant::rapport;

/// Taxe brute d'une rémunération annuelle `r` (centimes) : `taux_1` jusqu'à `seuil_1`, `taux_2` de `seuil_1` à `seuil_2`, `taux_3`
/// au-delà (taux en millionièmes).
pub fn taxe_remuneration(
    r: i64,
    seuil_1: i64,
    seuil_2: i64,
    taux_1: i64,
    taux_2: i64,
    taux_3: i64,
) -> i64 {
    let r = r.max(0);
    let p1 = r.min(seuil_1);
    let p2 = (r.min(seuil_2) - seuil_1).max(0);
    let p3 = (r - seuil_2).max(0);
    rapport(p1, taux_1, 1_000_000) + rapport(p2, taux_2, 1_000_000) + rapport(p3, taux_3, 1_000_000)
}

/// Résultat agrégé : (base assujettie totale, taxe brute, taxe due après abattement).
pub fn taxe_salaires(
    bruts_annuels: &[i64],
    coefficient_pm: i64,
    seuil_1: i64,
    seuil_2: i64,
    taux: (i64, i64, i64),
    abattement: i64,
) -> (i64, i64, i64) {
    let mut base = 0i64;
    let mut brute = 0i64;
    for b in bruts_annuels {
        let a = rapport((*b).max(0), coefficient_pm.clamp(0, 1_000_000), 1_000_000);
        base += a;
        brute += taxe_remuneration(a, seuil_1, seuil_2, taux.0, taux.1, taux.2);
    }
    (base, brute, (brute - abattement.max(0)).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Valeurs d'ESSAI (non réglementaires) : seuils 10 000 et 20 000 euros, taux 4 %, 8 %, 12 %.
    const S1: i64 = 1_000_000;
    const S2: i64 = 2_000_000;
    const T: (i64, i64, i64) = (40_000, 80_000, 120_000);

    #[test]
    fn tranches_par_salarie() {
        assert_eq!(taxe_remuneration(500_000, S1, S2, T.0, T.1, T.2), 20_000);
        assert_eq!(
            taxe_remuneration(1_500_000, S1, S2, T.0, T.1, T.2),
            40_000 + 40_000
        );
        assert_eq!(
            taxe_remuneration(3_000_000, S1, S2, T.0, T.1, T.2),
            40_000 + 80_000 + 120_000
        );
        assert_eq!(taxe_remuneration(-5, S1, S2, T.0, T.1, T.2), 0);
    }

    #[test]
    fn agrege_avec_coefficient_et_abattement() {
        let (base, brute, due) = taxe_salaires(&[500_000, 1_500_000], 500_000, S1, S2, T, 0);
        assert_eq!(base, 250_000 + 750_000);
        assert_eq!(brute, 10_000 + 30_000);
        assert_eq!(due, brute);
        let (_, _, due) = taxe_salaires(&[500_000], 1_000_000, S1, S2, T, 50_000);
        assert_eq!(due, 0);
        let (_, _, due) = taxe_salaires(&[1_500_000], 1_000_000, S1, S2, T, 30_000);
        assert_eq!(due, 50_000);
    }
}
