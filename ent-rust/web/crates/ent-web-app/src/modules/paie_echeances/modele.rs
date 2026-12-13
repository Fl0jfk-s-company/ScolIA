//! Logique d'écran pure des échéances RH (socle 49, lot RH-W3) : libellés et phrases. Le serveur reste l'autorité.

use chrono::NaiveDate;
use ent_web_ui::TonEtat;

pub fn libelle_nature(code: &str) -> &'static str {
    match code {
        "dpae" => "Déclaration préalable à l'embauche",
        "fin_essai" => "Fin de période d'essai",
        "fin_cdd" => "Fin de CDD",
        "visite" => "Visite d'information et de prévention",
        "entretien_parcours" => "Entretien de parcours professionnel",
        "bilan_8_ans" => "Bilan à huit ans",
        "titre_sejour" => "Titre de séjour",
        "signalement_dsn" => "Signalement DSN",
        "dsn_mensuelle" => "DSN mensuelle",
        _ => "Échéance",
    }
}

pub fn libelle_niveau(code: &str) -> &'static str {
    match code {
        "depassee" => "Dépassée",
        "aujourdhui" => "Aujourd'hui",
        "proche" => "Proche",
        _ => "À venir",
    }
}

pub fn ton_niveau(code: &str) -> TonEtat {
    match code {
        "depassee" => TonEtat::Mal,
        "aujourdhui" => TonEtat::Avertissement,
        "proche" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub fn phrase_date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « Dans 8 jours », « Demain », « Aujourd'hui », « En retard de 36 jours ».
pub fn phrase_delai(jours: i32) -> String {
    match jours {
        0 => "Aujourd'hui".to_string(),
        1 => "Demain".to_string(),
        j if j > 1 => format!("Dans {j} jours"),
        -1 => "En retard d'un jour".to_string(),
        j => format!("En retard de {} jours", -j),
    }
}

/// Qui est concerné : le matricule du salarié, ou l'établissement (DSN mensuelle).
pub fn phrase_concerne(matricule: Option<&str>) -> String {
    match matricule {
        Some(m) => format!("Salarié {m}"),
        None => "Établissement".to_string(),
    }
}

/// Compte rendu d'un recalcul.
pub fn phrase_recalcul(creees: i32, deplacees: i32, rouvertes: i32, closes: i32) -> String {
    if creees + deplacees + rouvertes + closes == 0 {
        return "Échéances à jour : rien n'a changé.".to_string();
    }
    format!("Échéances recalculées : {creees} créée(s), {deplacees} déplacée(s), {rouvertes} rouverte(s), {closes} close(s).")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delais_en_francais() {
        assert_eq!(phrase_delai(0), "Aujourd'hui");
        assert_eq!(phrase_delai(1), "Demain");
        assert_eq!(phrase_delai(8), "Dans 8 jours");
        assert_eq!(phrase_delai(-1), "En retard d'un jour");
        assert_eq!(phrase_delai(-36), "En retard de 36 jours");
    }

    #[test]
    fn libelles_et_tons() {
        assert_eq!(libelle_nature("fin_essai"), "Fin de période d'essai");
        assert_eq!(libelle_nature("x"), "Échéance");
        assert_eq!(libelle_niveau("depassee"), "Dépassée");
        assert_eq!(ton_niveau("depassee"), TonEtat::Mal);
        assert_eq!(ton_niveau("lointaine"), TonEtat::Neutre);
    }

    #[test]
    fn concerne_et_recalcul() {
        assert_eq!(phrase_concerne(Some("M12")), "Salarié M12");
        assert_eq!(phrase_concerne(None), "Établissement");
        assert_eq!(
            phrase_recalcul(0, 0, 0, 0),
            "Échéances à jour : rien n'a changé."
        );
        assert!(phrase_recalcul(6, 0, 0, 5).contains("6 créée(s)"));
        assert_eq!(
            phrase_date(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
            "01/12/2026"
        );
    }
}
