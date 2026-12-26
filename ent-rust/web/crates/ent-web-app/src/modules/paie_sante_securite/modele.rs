//! Logique d'écran pure de la santé et sécurité au travail (socle 49, lot RH-W6) : libellés et phrases. Aucune donnée
//! médicale : un avis est un code, un accident n'a ni description ni diagnostic.

use chrono::NaiveDate;
use ent_web_ui::TonEtat;

pub fn libelle_motif_visite(code: &str) -> &'static str {
    match code {
        "embauche" => "Visite d'embauche",
        "periodique" => "Visite périodique",
        "reprise" => "Visite de reprise",
        "pre_reprise" => "Visite de pré-reprise",
        "suivi_renforce" => "Suivi renforcé",
        _ => "Visite",
    }
}

pub fn libelle_etat_visite(code: &str) -> &'static str {
    match code {
        "a_demander" => "À demander",
        "demandee" => "Demandée",
        "realisee" => "Réalisée",
        _ => "Annulée",
    }
}

pub fn libelle_avis(code: &str) -> &'static str {
    match code {
        "apte" => "Apte",
        "apte_amenagements" => "Apte avec aménagements",
        "inapte" => "Inapte",
        _ => "Pas d'avis",
    }
}

pub fn libelle_lieu(code: &str) -> &'static str {
    match code {
        "etablissement" => "Dans l'établissement",
        "trajet" => "Sur le trajet",
        "mission" => "En mission",
        _ => "Autre lieu",
    }
}

pub fn libelle_affichage(code: &str) -> &'static str {
    match code {
        "horaires" => "Horaires de travail",
        "inspection_travail" => "Coordonnées de l'inspection du travail",
        "sante_travail" => "Service de santé au travail",
        "harcelement" => "Harcèlement moral et sexuel",
        "egalite" => "Égalité professionnelle",
        "danger_consignes_incendie" => "Consignes de sécurité et d'incendie",
        "convention_collective" => "Convention collective",
        "reglement_interieur" => "Règlement intérieur",
        "secours_urgence" => "Secours et numéros d'urgence",
        _ => "Affichage",
    }
}

/// État d'un affichage : jamais contrôlé, conforme ou non conforme.
pub fn etat_affichage(
    conforme: Option<bool>,
    verifie_le: Option<NaiveDate>,
) -> (&'static str, TonEtat) {
    match (conforme, verifie_le) {
        (Some(true), _) => ("Conforme", TonEtat::Ok),
        (Some(false), _) => ("Non conforme", TonEtat::Mal),
        (None, _) => ("Jamais contrôlé", TonEtat::Avertissement),
    }
}

/// Ce qui reste à faire pour un accident : déclaration à la caisse, signalement DSN.
pub fn reste_a_faire(
    benin: bool,
    declaree: bool,
    dsn_du: Option<NaiveDate>,
    dsn_fait: bool,
) -> Vec<&'static str> {
    let mut v = Vec::new();
    if !benin && !declaree {
        v.push("Déclaration à la caisse");
    }
    if dsn_du.is_some() && !dsn_fait {
        v.push("Signalement DSN");
    }
    v
}

/// Date d'un champ `date` (`AAAA-MM-JJ`), obligatoire.
pub fn lire_date(t: &str, quoi: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").map_err(|_| format!("Choisissez {quoi}."))
}

/// Date facultative : vide = aucune.
pub fn lire_date_option(t: &str, quoi: &str) -> Result<Option<NaiveDate>, String> {
    if t.trim().is_empty() {
        Ok(None)
    } else {
        lire_date(t, quoi).map(Some)
    }
}

pub fn libelle_salarie(matricule: &str, nom: Option<&str>) -> String {
    match nom {
        Some(n) => format!("{n} ({matricule})"),
        None => format!("Matricule {matricule}"),
    }
}

pub fn libelle_etat_action(code: &str) -> &'static str {
    match code {
        "a_faire" => "À faire",
        "en_cours" => "En cours",
        "faite" => "Faite",
        _ => "Abandonnée",
    }
}

pub fn phrase_date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn avis_et_visites_en_clair() {
        assert_eq!(libelle_avis("apte_amenagements"), "Apte avec aménagements");
        assert_eq!(libelle_avis("sans_avis"), "Pas d'avis");
        assert_eq!(libelle_motif_visite("pre_reprise"), "Visite de pré-reprise");
        assert_eq!(libelle_etat_visite("a_demander"), "À demander");
        assert_eq!(libelle_lieu("trajet"), "Sur le trajet");
    }

    #[test]
    fn affichages_et_etat() {
        assert_eq!(
            libelle_affichage("harcelement"),
            "Harcèlement moral et sexuel"
        );
        assert_eq!(etat_affichage(None, None).0, "Jamais contrôlé");
        assert_eq!(
            etat_affichage(Some(true), Some(j(12, 1))),
            ("Conforme", TonEtat::Ok)
        );
        assert_eq!(etat_affichage(Some(false), Some(j(12, 1))).1, TonEtat::Mal);
    }

    #[test]
    fn dates_et_libelles_de_saisie() {
        assert_eq!(lire_date("2026-12-09", "la date"), Ok(j(12, 9)));
        assert!(lire_date("", "la date").is_err());
        assert_eq!(lire_date_option("  ", "la date"), Ok(None));
        assert_eq!(libelle_salarie("M12", Some("Anne Roy")), "Anne Roy (M12)");
        assert_eq!(libelle_salarie("M12", None), "Matricule M12");
        assert_eq!(libelle_etat_action("faite"), "Faite");
    }

    #[test]
    fn accident_reste_a_faire() {
        assert_eq!(
            reste_a_faire(false, false, Some(j(12, 14)), false),
            ["Déclaration à la caisse", "Signalement DSN"]
        );
        assert_eq!(
            reste_a_faire(false, true, Some(j(12, 14)), false),
            ["Signalement DSN"]
        );
        assert!(reste_a_faire(true, false, None, false).is_empty());
        assert!(reste_a_faire(false, true, Some(j(12, 14)), true).is_empty());
    }
}
