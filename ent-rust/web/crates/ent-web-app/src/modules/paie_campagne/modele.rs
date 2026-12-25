//! Logique d'écran pure de la campagne de fin d'année (socle 49, lot RH21) : libellés et phrases. Le serveur reste l'autorité.

use chrono::NaiveDate;
use ent_web_ui::TonEtat;

use crate::noyau::temps::a_paris;

pub fn libelle_etape(code: &str) -> &'static str {
    match code {
        "parametres_nationaux" => "Paramètres nationaux du 1er janvier",
        "norme_dsn" => "Norme DSN de l'année",
        "avenants_epnl" => "Avenants de la convention EPNL",
        "jeu_reference" => "Jeu de référence de contrôle",
        "notes_version" => "Notes de version signées",
        "revue_externe" => "Revue externe",
        _ => "Étape",
    }
}

pub fn libelle_niveau(code: &str) -> &'static str {
    match code {
        "faite" => "Faite",
        "depassee" => "Dépassée",
        "proche" => "Proche",
        _ => "À venir",
    }
}

pub fn ton_niveau(code: &str) -> TonEtat {
    match code {
        "faite" => TonEtat::Ok,
        "depassee" => TonEtat::Mal,
        "proche" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn phrase_date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « Avant le 01/12/2026 » ou « Faite le 02/12/2026 ».
pub fn phrase_echeance(echeance: NaiveDate, faite_le: Option<NaiveDate>) -> String {
    match faite_le {
        Some(f) => format!("Faite le {}", phrase_date(f)),
        None => format!("Avant le {}", phrase_date(echeance)),
    }
}

/// Phrase d'alerte sur les paramètres sans valeur validée.
pub fn phrase_manquants(n: usize, annee: i32) -> Option<String> {
    match n {
        0 => None,
        1 => Some(format!(
            "1 paramètre national n'a pas encore de valeur validée au 1er janvier {annee}."
        )),
        n => Some(format!(
            "{n} paramètres nationaux n'ont pas encore de valeur validée au 1er janvier {annee}."
        )),
    }
}

/// « Signée le … » ou « À signer par une autre personne que le rédacteur ».
pub fn phrase_signature(signe_le: Option<chrono::DateTime<chrono::Utc>>) -> String {
    match signe_le {
        Some(d) => format!("Signée le {}", a_paris(d).format("%d/%m/%Y")),
        None => "À signer par une autre personne que le rédacteur".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn phrases() {
        assert_eq!(phrase_echeance(d(2026, 12, 1), None), "Avant le 01/12/2026");
        assert_eq!(
            phrase_echeance(d(2026, 12, 1), Some(d(2026, 11, 30))),
            "Faite le 30/11/2026"
        );
        assert_eq!(phrase_manquants(0, 2027), None);
        assert!(phrase_manquants(1, 2027)
            .unwrap()
            .starts_with("1 paramètre national "));
        assert!(phrase_manquants(3, 2027)
            .unwrap()
            .starts_with("3 paramètres nationaux"));
        assert_eq!(libelle_niveau("depassee"), "Dépassée");
        assert_eq!(libelle_etape("inconnue"), "Étape");
        assert!(phrase_signature(None).contains("autre personne"));
        // 23 h 30 UTC un 31 décembre : déjà le 1er janvier à Paris.
        let tard = d(2026, 12, 31).and_hms_opt(23, 30, 0).unwrap().and_utc();
        assert_eq!(phrase_signature(Some(tard)), "Signée le 01/01/2027");
    }
}
