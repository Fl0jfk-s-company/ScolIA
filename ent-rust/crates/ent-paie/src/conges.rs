//! Congés payés : indemnité par comparaison maintien / dixième, provision (socle 49, RH13b). Fonctions pures, entiers seulement.
//!
//! Aucune valeur réglementaire dans le code (R-RH53) : le taux du dixième, le droit annuel et le diviseur du jour sont lus au
//! référentiel par l'appelant. Hypothèses À CONFIRMER par l'expert paie : la période de référence va du 1er juin au 31 mai, le brut
//! de référence est la somme des bruts des bulletins validés de cette période, un jour de congé vaut le mensuel divisé par le
//! diviseur du jour ouvrable.

use crate::montant::rapport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseIndemnite {
    Maintien,
    Dixieme,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndemniteConges {
    pub maintien_centimes: i64,
    pub dixieme_centimes: i64,
    pub retenu_centimes: i64,
    pub base: BaseIndemnite,
}

/// Indemnité pour `jours_pris_milli` jours de congés : le plus favorable du maintien de salaire et du dixième de la rémunération
/// brute de la période de référence rapporté aux jours pris (art. L3141-24). À égalité, le maintien.
pub fn indemnite_conges(
    brut_reference_centimes: i64,
    taux_dixieme_pm: i64,
    jours_droit_annuel: i64,
    jours_pris_milli: i64,
    salaire_mensuel_centimes: i64,
    diviseur_jour: i64,
) -> IndemniteConges {
    let dixieme_total = rapport(
        brut_reference_centimes.max(0),
        taux_dixieme_pm.max(0),
        1_000_000,
    );
    let dixieme = rapport(
        dixieme_total,
        jours_pris_milli.max(0),
        1000 * jours_droit_annuel.max(1),
    );
    let maintien = rapport(
        salaire_mensuel_centimes.max(0),
        jours_pris_milli.max(0),
        1000 * diviseur_jour.max(1),
    );
    let (retenu, base) = if dixieme > maintien {
        (dixieme, BaseIndemnite::Dixieme)
    } else {
        (maintien, BaseIndemnite::Maintien)
    };
    IndemniteConges {
        maintien_centimes: maintien,
        dixieme_centimes: dixieme,
        retenu_centimes: retenu,
        base,
    }
}

/// Valeur d'un solde de congés : (indemnités, charges), en centimes. `solde_jours_milli` négatif compte pour zéro.
pub fn provision(
    solde_jours_milli: i64,
    salaire_mensuel_centimes: i64,
    diviseur_jour: i64,
    taux_charges_pm: i64,
) -> (i64, i64) {
    let indemnites = rapport(
        salaire_mensuel_centimes.max(0),
        solde_jours_milli.max(0),
        1000 * diviseur_jour.max(1),
    );
    (
        indemnites,
        rapport(indemnites, taux_charges_pm.max(0), 1_000_000),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_plus_favorable_des_deux() {
        // Brut de référence 24 000 €, dixième 2 400 €, 30 jours de droit : 5 jours pris valent 400 € ; mensuel 2 000 € / 26 × 5 = 384,62 €.
        let i = indemnite_conges(2_400_000, 100_000, 30, 5_000, 200_000, 26);
        assert_eq!(i.dixieme_centimes, 40_000);
        assert_eq!(i.maintien_centimes, 38_462);
        assert_eq!(
            (i.retenu_centimes, i.base),
            (40_000, BaseIndemnite::Dixieme)
        );
        // Salaire en hausse : le maintien l'emporte.
        let i = indemnite_conges(2_400_000, 100_000, 30, 5_000, 260_000, 26);
        assert_eq!(i.maintien_centimes, 50_000);
        assert_eq!(i.base, BaseIndemnite::Maintien);
        // Égalité : le maintien.
        let i = indemnite_conges(2_400_000, 100_000, 30, 5_000, 208_000, 26);
        assert_eq!(i.maintien_centimes, 40_000);
        assert_eq!(i.base, BaseIndemnite::Maintien);
    }

    #[test]
    fn provision_et_charges() {
        // 10 jours à 2 000 € / 26 : 769,23 € ; charges à 42 % : 323,08 €.
        assert_eq!(provision(10_000, 200_000, 26, 420_000), (76_923, 32_308));
        assert_eq!(provision(-500, 200_000, 26, 420_000), (0, 0));
    }
}
