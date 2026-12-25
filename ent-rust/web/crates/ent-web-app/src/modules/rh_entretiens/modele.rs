//! Logique d'écran pure des entretiens professionnels (socle 49, RH8) : libellés et phrases. Le serveur reste l'autorité.

use chrono::NaiveDate;
use ent_web_ui::TonEtat;

pub fn libelle_type(code: &str) -> &'static str {
    match code {
        "parcours" => "Entretien de parcours professionnel",
        "bilan_8_ans" => "Bilan à huit ans",
        "retour_absence" => "Entretien de retour d'absence",
        "annuel" => "Entretien annuel",
        _ => "Entretien",
    }
}

pub fn ton(en_retard: bool) -> TonEtat {
    if en_retard {
        TonEtat::Mal
    } else {
        TonEtat::Neutre
    }
}

pub fn phrase_echeance(le: NaiveDate, en_retard: bool) -> String {
    let d = le.format("%d/%m/%Y");
    if en_retard {
        format!("À tenir depuis le {d}")
    } else {
        format!("À tenir avant le {d}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_et_tons() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(phrase_echeance(d, true), "À tenir depuis le 01/12/2026");
        assert_eq!(phrase_echeance(d, false), "À tenir avant le 01/12/2026");
        assert_eq!(ton(true), TonEtat::Mal);
        assert_eq!(ton(false), TonEtat::Neutre);
        assert_eq!(libelle_type("bilan_8_ans"), "Bilan à huit ans");
        assert_eq!(libelle_type("x"), "Entretien");
    }
}
