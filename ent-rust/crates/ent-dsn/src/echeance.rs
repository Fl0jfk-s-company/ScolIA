//! Échéance de dépôt de la DSN mensuelle (RR-34) : le 5 ou le 15 du mois suivant, à midi, reportée au jour ouvrable suivant.

use crate::date::{est_ouvre, Date};

/// Jour d'échéance de l'employeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JourEcheance {
    Cinq,
    Quinze,
}

/// 5 pour les employeurs de 50 salariés et plus dont la paie est celle du mois, 15 sinon. [V-sec, à confirmer par l'expert paie]
pub fn jour_echeance(cinquante_et_plus: bool, paie_decalee: bool) -> JourEcheance {
    if cinquante_et_plus && !paie_decalee {
        JourEcheance::Cinq
    } else {
        JourEcheance::Quinze
    }
}

/// Date limite de dépôt de la DSN du mois `(annee, mois)` ; l'heure limite est midi.
pub fn echeance_depot(annee: i32, mois: u8, jour: JourEcheance) -> Option<Date> {
    if !(1..=12).contains(&mois) {
        return None;
    }
    let (a, m) = if mois == 12 {
        (annee + 1, 1)
    } else {
        (annee, mois + 1)
    };
    let j = match jour {
        JourEcheance::Cinq => 5,
        JourEcheance::Quinze => 15,
    };
    let mut d = Date::new(a, m, j)?;
    while !est_ouvre(&d) {
        d = d.ajouter_jours(1);
    }
    Some(d)
}
