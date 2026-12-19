//! Annualisation du temps de travail : régularisation de fin de période (socle 49, RH13e). Fonctions pures, entiers seulement.
//!
//! Aucune valeur réglementaire dans le code (R-RH53) : la durée annuelle et la majoration viennent du référentiel. Hypothèses À
//! CONFIRMER par l'expert paie : les heures au-delà du dû sont toutes payées à la même majoration (pas de coupure par semaine) ; un
//! manque d'heures n'est constaté qu'à titre d'information (jamais retenu automatiquement) ; le taux horaire est le salaire de base
//! rapporté aux heures du contrat.

use crate::montant::rapport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensRegularisation {
    /// Heures au-delà du dû : à payer majorées.
    APayer,
    /// Heures en deçà du dû : constat, sans retenue automatique.
    Manque,
    Neutre,
}

impl SensRegularisation {
    pub fn code(self) -> &'static str {
        match self {
            SensRegularisation::APayer => "a_payer",
            SensRegularisation::Manque => "manque",
            SensRegularisation::Neutre => "neutre",
        }
    }
}

/// Heures dues sur la période : durée annuelle du référentiel proratisée par l'horaire du contrat rapporté au temps plein (centièmes).
pub fn heures_dues(
    annuelles_centiemes: i64,
    contrat_centiemes: i64,
    temps_plein_centiemes: i64,
) -> i64 {
    rapport(
        annuelles_centiemes.max(0),
        contrat_centiemes.max(0),
        temps_plein_centiemes,
    )
}

/// Taux horaire : le salaire de base mensuel rapporté aux heures mensuelles du contrat (centièmes).
pub fn taux_horaire(salaire_base_centimes: i64, contrat_centiemes: i64) -> i64 {
    rapport(salaire_base_centimes.max(0), 100, contrat_centiemes.max(1))
}

/// Régularisation : (sens, écart en centièmes d'heure, montant en centimes). Le montant n'est non nul que pour des heures à payer.
pub fn regularisation(
    effectuees_centiemes: i64,
    dues_centiemes: i64,
    taux_horaire_centimes: i64,
    majoration_pm: i64,
) -> (SensRegularisation, i64, i64) {
    if effectuees_centiemes > dues_centiemes {
        let ecart = effectuees_centiemes - dues_centiemes;
        let horaire_majore = rapport(
            taux_horaire_centimes.max(0),
            1_000_000 + majoration_pm.max(0),
            1_000_000,
        );
        (
            SensRegularisation::APayer,
            ecart,
            rapport(horaire_majore, ecart, 100),
        )
    } else if effectuees_centiemes < dues_centiemes {
        (
            SensRegularisation::Manque,
            dues_centiemes - effectuees_centiemes,
            0,
        )
    } else {
        (SensRegularisation::Neutre, 0, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dues_et_taux() {
        // Valeurs d'ESSAI : 1 600 h par an, mi-temps (7 500 sur 15 000).
        assert_eq!(heures_dues(160_000, 7_500, 15_000), 80_000);
        // 1 500,00 euros pour 100,00 h par mois = 15,00 euros de l'heure.
        assert_eq!(taux_horaire(150_000, 10_000), 1_500);
    }

    #[test]
    fn sens_et_montant() {
        // 10 h de plus, 15 euros de l'heure, majoration 25 % : 10 × 18,75 = 187,50 euros.
        let (s, e, m) = regularisation(81_000, 80_000, 1_500, 250_000);
        assert_eq!((s, e, m), (SensRegularisation::APayer, 1_000, 18_750));
        let (s, e, m) = regularisation(79_000, 80_000, 1_500, 250_000);
        assert_eq!((s, e, m), (SensRegularisation::Manque, 1_000, 0));
        assert_eq!(
            regularisation(80_000, 80_000, 1_500, 250_000),
            (SensRegularisation::Neutre, 0, 0)
        );
    }
}
