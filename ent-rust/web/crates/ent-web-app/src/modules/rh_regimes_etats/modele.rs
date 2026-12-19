//! Logique d'écran pure des régimes d'engagement et des états payeurs (socle 49, RH23 et RH24) : libellés et phrases.

use chrono::{Datelike, NaiveDate};
use ent_web_ui::TonEtat;

pub fn libelle_nature(code: &str) -> String {
    match code {
        "aed" => "Assistant d'éducation".into(),
        "aesh" => "Accompagnant d'élèves en situation de handicap".into(),
        "pec" => "Parcours emploi compétences".into(),
        "maitre_contractuel" => "Maître contractuel".into(),
        "vacation" => "Vacataire".into(),
        autre => autre.replace('_', " "),
    }
}

pub fn libelle_motif(code: &str) -> &'static str {
    match code {
        "sans_regime" => "Aucun régime n'est encore proposé",
        "a_confirmer" => "Un régime est proposé et attend votre confirmation",
        _ => "À revoir",
    }
}

pub fn libelle_traitement(code: &str) -> &'static str {
    match code {
        "paie" => "Payé par l'établissement (paie ScolIA)",
        "suivi_etat" => "Payé par l'État : suivi et état mensuel",
        "suivi" => "Suivi seulement",
        "rien" => "Aucun traitement",
        _ => "Traitement inconnu",
    }
}

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "prepare" => "Préparé",
        "controle" => "Contrôlé",
        "arrete" => "Arrêté et signé",
        "remis" => "Remis au payeur",
        "accuse" => "Accusé de réception reçu",
        _ => "État inconnu",
    }
}

pub fn libelle_controle(code: &str) -> &'static str {
    match code {
        "engagement_sans_regime" => "Un engagement n'a pas de régime confirmé",
        "contrat_echu" => "Un contrat est échu",
        "ligne_hors_mois" => "Une ligne sort du mois de l'état",
        "etat_vide" => "L'état ne contient aucune ligne",
        "ecart_mois_precedent" => "Écart important avec le mois précédent",
        _ => "Anomalie à examiner",
    }
}

pub fn ton_etat(code: &str, en_retard: bool) -> TonEtat {
    if en_retard {
        TonEtat::Mal
    } else if code == "remis" || code == "accuse" {
        TonEtat::Ok
    } else {
        TonEtat::Neutre
    }
}

/// « décembre 2026 » à partir du premier jour du mois.
pub fn phrase_mois(d: NaiveDate) -> String {
    const M: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    format!("{} {}", M[d.month0() as usize], d.year())
}

/// Premier jour du mois, décalé de `delta` mois.
pub fn mois_decale(d: NaiveDate, delta: i32) -> NaiveDate {
    let total = d.year() * 12 + d.month0() as i32 + delta;
    NaiveDate::from_ymd_opt(total.div_euclid(12), total.rem_euclid(12) as u32 + 1, 1).unwrap_or(d)
}

/// Effectif d'un régime : un nombre, ou « masqué » sous le seuil de diffusion (R-RH25).
pub fn phrase_effectif(effectif: Option<i64>, masque: bool) -> String {
    match (effectif, masque) {
        (Some(n), false) => format!("{n} agent{}", if n > 1 { "s" } else { "" }),
        _ => "Effectif masqué (sous le seuil de diffusion)".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn mois_et_decalages() {
        assert_eq!(phrase_mois(d(2026, 12, 1)), "décembre 2026");
        assert_eq!(mois_decale(d(2026, 12, 15), 1), d(2027, 1, 1));
        assert_eq!(mois_decale(d(2026, 1, 1), -1), d(2025, 12, 1));
        assert_eq!(mois_decale(d(2026, 6, 30), 0), d(2026, 6, 1));
    }

    #[test]
    fn effectif_masque_ou_non() {
        assert_eq!(phrase_effectif(Some(1), false), "1 agent");
        assert_eq!(phrase_effectif(Some(4), false), "4 agents");
        assert!(phrase_effectif(None, true).contains("masqué"));
        // Même si une valeur fuitait avec le drapeau « masqué », rien ne s'affiche.
        assert!(phrase_effectif(Some(2), true).contains("masqué"));
    }

    #[test]
    fn libelles_et_tons() {
        assert_eq!(libelle_nature("aed"), "Assistant d'éducation");
        assert_eq!(libelle_nature("autre_chose"), "autre chose");
        assert!(libelle_controle("etat_vide").contains("aucune ligne"));
        assert_eq!(ton_etat("prepare", true), TonEtat::Mal);
        assert_eq!(ton_etat("remis", false), TonEtat::Ok);
        assert_eq!(ton_etat("prepare", false), TonEtat::Neutre);
        assert_eq!(libelle_etat("arrete"), "Arrêté et signé");
        assert!(libelle_traitement("suivi_etat").contains("État"));
    }
}
