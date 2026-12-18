//! Absences : retenue selon la méthode choisie, maintien de salaire légal (socle 49, RH13a). Fonctions pures, entiers seulement.
//!
//! **Aucune valeur réglementaire dans le code** (R-RH53) : taux, durées, carence et ancienneté minimale sont passés par l'appelant
//! (lus au référentiel validé). Ce module ne contient que des règles de calcul. Ce qui dépend d'un choix de l'expert paie est
//! signalé « À CONFIRMER » ; la convention collective (chapitre 7 de l'EPNL) n'est **pas** codée ici : ses règles ne sont pas connues.

use crate::montant::rapport;

/// Méthode de retenue d'une absence non rémunérée ou d'un arrêt (paramétrée par nature, À CONFIRMER par l'expert paie).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MethodeRetenue {
    /// Heures réelles d'absence rapportées aux heures du mois.
    HeuresReelles,
    /// Jours ouvrés d'absence rapportés aux jours ouvrés du mois.
    JoursOuvres,
    /// Jours calendaires d'absence rapportés aux jours du mois.
    JoursCalendaires,
}

impl MethodeRetenue {
    pub fn depuis_code(c: &str) -> Option<Self> {
        match c {
            "heures_reelles" => Some(Self::HeuresReelles),
            "jours_ouvres" => Some(Self::JoursOuvres),
            "jours_calendaires" => Some(Self::JoursCalendaires),
            _ => None,
        }
    }
}

/// Le mois : heures du contrat, jours ouvrés (lundi au vendredi, jours fériés **non** déduits : À CONFIRMER) et jours calendaires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoisPaie {
    pub contrat_heures_centiemes: i64,
    pub jours_ouvres: i64,
    pub jours_calendaires: i64,
}

/// Nombre de jours du lundi au vendredi d'un mois (`annee`, `mois` 1 à 12) et nombre de jours du mois.
pub fn jours_du_mois(annee: i32, mois: u32) -> Option<(i64, i64)> {
    // Jour de la semaine du 1er (0 = lundi) par la congruence de Zeller adaptée, sans dépendance.
    let (a, m) = if mois < 3 {
        (annee - 1, mois + 12)
    } else {
        (annee, mois)
    };
    if !(1..=12).contains(&mois) {
        return None;
    }
    let k = a.rem_euclid(100);
    let j = a.div_euclid(100);
    let h = (1 + (13 * (m as i32 + 1)) / 5 + k + k / 4 + j / 4 + 5 * j).rem_euclid(7);
    // h : 0 = samedi, 1 = dimanche, 2 = lundi … 6 = vendredi.
    let premier = (h + 5).rem_euclid(7); // 0 = lundi
    let bissextile = (annee % 4 == 0 && annee % 100 != 0) || annee % 400 == 0;
    let nb = match mois {
        2 => {
            if bissextile {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let ouvres = (0..nb)
        .filter(|d| (i64::from(premier) + d).rem_euclid(7) < 5)
        .count() as i64;
    Some((ouvres, nb))
}

/// Heures équivalentes (centièmes) d'une absence, pour que la retenue du moteur (heures rapportées aux heures du mois) donne le
/// montant de la méthode choisie. `heures_centiemes` : absence mesurée en heures ; `jours_milliemes` : absence mesurée en jours.
pub fn heures_equivalentes(
    methode: MethodeRetenue,
    heures_centiemes: i64,
    jours_milliemes: i64,
    mois: &MoisPaie,
) -> i64 {
    match methode {
        MethodeRetenue::HeuresReelles => {
            if jours_milliemes > 0 {
                // Absence en jours avec méthode « heures réelles » : un jour vaut les heures du mois sur les jours ouvrés.
                rapport(
                    jours_milliemes,
                    mois.contrat_heures_centiemes,
                    1000 * mois.jours_ouvres.max(1),
                )
            } else {
                heures_centiemes
            }
        }
        MethodeRetenue::JoursOuvres => rapport(
            jours_milliemes,
            mois.contrat_heures_centiemes,
            1000 * mois.jours_ouvres.max(1),
        ),
        MethodeRetenue::JoursCalendaires => rapport(
            jours_milliemes,
            mois.contrat_heures_centiemes,
            1000 * mois.jours_calendaires.max(1),
        ),
    }
}

/// Règle légale de maintien de salaire en cas de maladie (art. L1226-1 et D1226-1 à D1226-3 du Code du travail), valeurs lues au
/// référentiel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegleMaintien {
    /// Taux du maintien pendant la première période (millionièmes, 900 000 = 90 %) puis la seconde (666 667 = 66,67 %).
    pub taux_1_pm: i64,
    pub taux_2_pm: i64,
    /// Durée de chaque période (jours), avant majoration d'ancienneté.
    pub jours_base: i64,
    /// Jours de carence (maladie non professionnelle).
    pub carence_jours: i64,
    /// Ancienneté minimale (années).
    pub anciennete_min_annees: i64,
    /// Jours en plus de chaque période par tranche entière de 5 ans d'ancienneté au-delà de l'ancienneté minimale, avec un plafond.
    pub jours_par_5_ans: i64,
    pub jours_max: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaintienCalcule {
    pub jours_carence: i64,
    pub jours_taux_1: i64,
    pub jours_taux_2: i64,
    /// Jours du mois sans maintien (au-delà des périodes, ou ancienneté insuffisante).
    pub jours_sans_maintien: i64,
    /// Rémunération garantie sur les jours maintenus.
    pub garanti_centimes: i64,
    /// IJSS brutes déduites (versées au salarié ou à l'employeur subrogé).
    pub ijss_deduites_centimes: i64,
    /// Complément à la charge de l'employeur : `garanti - IJSS`, jamais négatif.
    pub complement_centimes: i64,
}

/// Durée d'une période de maintien (jours) selon l'ancienneté.
pub fn duree_periode(regle: &RegleMaintien, anciennete_annees: i64) -> i64 {
    let tranches = if regle.jours_par_5_ans > 0 && anciennete_annees > regle.anciennete_min_annees
    {
        (anciennete_annees - regle.anciennete_min_annees) / 5
    } else {
        0
    };
    (regle.jours_base + tranches * regle.jours_par_5_ans).min(regle.jours_max.max(regle.jours_base))
}

/// Maintien du mois pour un arrêt maladie. `jours_deja` : jours d'arrêt déjà écoulés avant ce mois dans le même arrêt (carence
/// comprise) ; `jours_mois` : jours d'arrêt du mois ; `salaire_jour_centimes` : rémunération brute d'un jour (mensuel rapporté à
/// 30 jours : À CONFIRMER) ; `avec_carence` : faux pour un accident du travail ou une maladie professionnelle.
pub fn maintien_legal(
    regle: &RegleMaintien,
    anciennete_annees: i64,
    avec_carence: bool,
    jours_deja: i64,
    jours_mois: i64,
    salaire_jour_centimes: i64,
    ijss_mois_centimes: i64,
) -> MaintienCalcule {
    let mut m = MaintienCalcule::default();
    let jours_mois = jours_mois.max(0);
    let jours_deja = jours_deja.max(0);
    if anciennete_annees < regle.anciennete_min_annees {
        m.jours_sans_maintien = jours_mois;
        return m;
    }
    let carence = if avec_carence { regle.carence_jours } else { 0 };
    let d = duree_periode(regle, anciennete_annees);
    for i in jours_deja..jours_deja + jours_mois {
        if i < carence {
            m.jours_carence += 1;
        } else if i < carence + d {
            m.jours_taux_1 += 1;
        } else if i < carence + 2 * d {
            m.jours_taux_2 += 1;
        } else {
            m.jours_sans_maintien += 1;
        }
    }
    m.garanti_centimes = rapport(
        salaire_jour_centimes,
        m.jours_taux_1 * regle.taux_1_pm + m.jours_taux_2 * regle.taux_2_pm,
        1_000_000,
    );
    let deduites = if m.jours_taux_1 + m.jours_taux_2 > 0 {
        ijss_mois_centimes.max(0)
    } else {
        0
    };
    m.ijss_deduites_centimes = deduites.min(m.garanti_centimes);
    m.complement_centimes = (m.garanti_centimes - deduites).max(0);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGLE: RegleMaintien = RegleMaintien {
        taux_1_pm: 900_000,
        taux_2_pm: 666_667,
        jours_base: 30,
        carence_jours: 7,
        anciennete_min_annees: 1,
        jours_par_5_ans: 10,
        jours_max: 90,
    };

    #[test]
    fn jours_ouvres_de_quelques_mois() {
        // Décembre 2026 : 31 jours, 23 jours du lundi au vendredi ; février 2024 : 29 jours, 21 jours ouvrés.
        assert_eq!(jours_du_mois(2026, 12), Some((23, 31)));
        assert_eq!(jours_du_mois(2024, 2), Some((21, 29)));
        assert_eq!(jours_du_mois(2026, 2), Some((20, 28)));
        assert_eq!(jours_du_mois(2026, 13), None);
    }

    #[test]
    fn equivalence_des_methodes() {
        let mois = MoisPaie {
            contrat_heures_centiemes: 15_167,
            jours_ouvres: 21,
            jours_calendaires: 30,
        };
        // 2 jours ouvrés sur 21 : 15 167 × 2 / 21 = 1 444,48 → 1 444 centièmes.
        assert_eq!(
            heures_equivalentes(MethodeRetenue::JoursOuvres, 0, 2_000, &mois),
            1_444
        );
        // 3 jours calendaires sur 30 : un dixième des heures.
        assert_eq!(
            heures_equivalentes(MethodeRetenue::JoursCalendaires, 0, 3_000, &mois),
            1_517
        );
        // Heures réelles : inchangé.
        assert_eq!(
            heures_equivalentes(MethodeRetenue::HeuresReelles, 700, 0, &mois),
            700
        );
        assert_eq!(MethodeRetenue::depuis_code("jours_ouvres"), Some(MethodeRetenue::JoursOuvres));
        assert_eq!(MethodeRetenue::depuis_code("x"), None);
    }

    #[test]
    fn duree_selon_anciennete() {
        assert_eq!(duree_periode(&REGLE, 1), 30);
        assert_eq!(duree_periode(&REGLE, 6), 40);
        assert_eq!(duree_periode(&REGLE, 11), 50);
        assert_eq!(duree_periode(&REGLE, 60), 90);
    }

    #[test]
    fn maintien_avec_carence_et_deux_taux() {
        // 100 € par jour, 12 jours d'arrêt dans le mois, ancienneté 3 ans : 7 carence, 5 à 90 %.
        let m = maintien_legal(&REGLE, 3, true, 0, 12, 10_000, 0);
        assert_eq!((m.jours_carence, m.jours_taux_1, m.jours_taux_2), (7, 5, 0));
        assert_eq!(m.garanti_centimes, 45_000);
        assert_eq!(m.complement_centimes, 45_000);
        // Mois suivant : 40 jours déjà écoulés (7 + 30 à 90 %, puis 3 à 66,67 %), 31 jours d'arrêt : 27 à 66,67 %, puis plus rien.
        let m = maintien_legal(&REGLE, 3, true, 40, 31, 10_000, 0);
        assert_eq!((m.jours_taux_1, m.jours_taux_2, m.jours_sans_maintien), (0, 27, 4));
        assert_eq!(m.garanti_centimes, 180_000); // 27 × 100 € × 0,666667 = 1 800,0009 → 1 800,00 €
    }

    #[test]
    fn maintien_deduit_les_ijss_et_respecte_l_anciennete() {
        let m = maintien_legal(&REGLE, 3, true, 0, 12, 10_000, 30_000);
        assert_eq!(m.complement_centimes, 15_000);
        assert_eq!(m.ijss_deduites_centimes, 30_000);
        // IJSS supérieures au garanti : complément nul, jamais négatif.
        let m = maintien_legal(&REGLE, 3, true, 0, 12, 10_000, 90_000);
        assert_eq!(m.complement_centimes, 0);
        // Moins d'un an d'ancienneté : aucun maintien.
        let m = maintien_legal(&REGLE, 0, true, 0, 12, 10_000, 0);
        assert_eq!((m.jours_sans_maintien, m.garanti_centimes), (12, 0));
        // Accident du travail : pas de carence.
        let m = maintien_legal(&REGLE, 3, false, 0, 4, 10_000, 0);
        assert_eq!((m.jours_carence, m.jours_taux_1), (0, 4));
    }
}
