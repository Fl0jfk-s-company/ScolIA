//! Taxe sur les salaires (socle 49, RH19b). Fonction pure, entiers seulement ; aucun taux ni seuil dans le code (R-RH53) : ils
//! sont lus au référentiel par l'appelant. Liquidation (BOFiP BOI-TPS-TS-30 ; notice 2502) : barème sur la rémunération annuelle
//! **entière** de chaque salarié, puis coefficient d'assujettissement de l'employeur, puis franchise, décote, et enfin abattement
//! des associations. L'arrondi fiscal à l'euro n'est pas appliqué [NV : expert-comptable].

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

/// Assiette d'un bulletin (CGI, art. 231 : celle de la CSG, sans l'abattement de 1,75 %) : brut et contributions patronales de
/// prévoyance et de santé. Apprenti ou stagiaire : la seule part soumise à la CSG, retrouvée depuis la base de la ligne CSG
/// (0 sans ligne : entièrement exonérée).
pub fn assiette_bulletin(
    brut: i64,
    prevoyance_sante_pat: i64,
    base_csg: i64,
    abattement_csg_pm: i64,
    apprenti_ou_stagiaire: bool,
) -> i64 {
    if !apprenti_ou_stagiaire {
        return (brut + prevoyance_sante_pat).max(0);
    }
    if base_csg <= 0 {
        return 0;
    }
    let part = (base_csg - prevoyance_sante_pat).max(0);
    rapport(
        part,
        1_000_000,
        1_000_000 - abattement_csg_pm.clamp(0, 500_000),
    ) + prevoyance_sante_pat
}

/// Résultat agrégé sans franchise ni décote : (base assujettie totale, taxe brute, taxe après abattement).
pub fn taxe_salaires(
    bruts_annuels: &[i64],
    coefficient_pm: i64,
    seuil_1: i64,
    seuil_2: i64,
    taux: (i64, i64, i64),
    abattement: i64,
) -> (i64, i64, i64) {
    taxe_salaires_avec_franchise(
        bruts_annuels,
        coefficient_pm,
        seuil_1,
        seuil_2,
        taux,
        (0, 0),
        abattement,
    )
}

/// Comme [`taxe_salaires`], avec `(franchise, plafond de décote)` : rien n'est dû jusqu'à la franchise ; entre la franchise et le
/// plafond, la taxe est réduite des trois quarts de l'écart au plafond (CGI, art. 1679). La taxe brute rendue est celle d'après le
/// coefficient, avant franchise et décote.
pub fn taxe_salaires_avec_franchise(
    bruts_annuels: &[i64],
    coefficient_pm: i64,
    seuil_1: i64,
    seuil_2: i64,
    taux: (i64, i64, i64),
    (franchise, plafond_decote): (i64, i64),
    abattement: i64,
) -> (i64, i64, i64) {
    let coef = coefficient_pm.clamp(0, 1_000_000);
    let mut base = 0i64;
    let mut pleine = 0i64;
    for b in bruts_annuels {
        base += rapport((*b).max(0), coef, 1_000_000);
        pleine += taxe_remuneration(*b, seuil_1, seuil_2, taux.0, taux.1, taux.2);
    }
    let brute = rapport(pleine, coef, 1_000_000);
    let apres_decote = if brute <= franchise {
        0
    } else if brute <= plafond_decote {
        (brute - rapport(plafond_decote - brute, 3, 4)).max(0)
    } else {
        brute
    };
    (base, brute, (apres_decote - abattement.max(0)).max(0))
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
        // Barème sur la rémunération entière (20 000 + 80 000), puis coefficient de 50 %.
        assert_eq!(brute, (20_000 + 80_000) / 2);
        assert_eq!(due, brute);
        let (_, _, due) = taxe_salaires(&[500_000], 1_000_000, S1, S2, T, 50_000);
        assert_eq!(due, 0);
        let (_, _, due) = taxe_salaires(&[1_500_000], 1_000_000, S1, S2, T, 30_000);
        assert_eq!(due, 50_000);
    }

    #[test]
    fn franchise_et_decote() {
        // Franchise 1 200 euros, décote jusqu'à 2 040 euros.
        let f = (120_000, 204_000);
        // Taxe de 1 % sur toute la rémunération : la rémunération donne directement la taxe (× 100).
        let due = |r: i64, abattement: i64| {
            taxe_salaires_avec_franchise(
                &[r],
                1_000_000,
                i64::MAX,
                i64::MAX,
                (10_000, 0, 0),
                f,
                abattement,
            )
            .2
        };
        assert_eq!(due(12_000_000, 0), 0, "1 200 euros : sous la franchise");
        // 1 600 euros : 1 600 − 3/4 × 440 = 1 270 euros.
        assert_eq!(due(16_000_000, 0), 127_000);
        assert_eq!(
            due(20_400_000, 0),
            204_000,
            "au plafond de décote : aucune décote"
        );
        // L'abattement vient après la décote.
        assert_eq!(due(16_000_000, 100_000), 27_000);
    }
}
