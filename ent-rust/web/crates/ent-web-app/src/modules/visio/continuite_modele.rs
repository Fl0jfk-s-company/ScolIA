//! Logique d'écran de la continuité pédagogique (pure, testée en natif).

use chrono::NaiveDate;
use ent_web_api::{ActivationContinuite, LigneClasseContinuite};

pub const SCENARIOS: [(&str, &str); 4] = [
    ("distance_totale", "Tout à distance"),
    ("hybride_demi_groupes", "En demi-groupes alternés"),
    ("hybride_niveaux", "Alterné par niveaux"),
    ("classe_fermee", "Classes fermées"),
];

pub const MOTIFS: [(&str, &str); 5] = [
    ("intemperies", "Intempéries"),
    ("epidemie", "Épidémie"),
    ("travaux", "Travaux"),
    ("securite", "Sécurité"),
    ("autre", "Autre"),
];

pub const MOYENS: [(&str, &str); 6] = [
    ("telephone", "Téléphone"),
    ("message", "Message"),
    ("visio", "Visio"),
    ("visite", "Visite"),
    ("sur_place", "Sur place"),
    ("autre", "Autre"),
];

pub const SECTIONS: [(&str, &str); 6] = [
    ("outils", "Outils utilisés"),
    ("communication", "Communication avec les familles"),
    ("materiel", "Matériel prêté"),
    ("evaluation", "Évaluation pendant la période"),
    ("bilan", "Bilan"),
    ("autre", "Autre"),
];

pub fn libelle<'a>(liste: &[(&'a str, &'a str)], code: &str) -> String {
    liste
        .iter()
        .find(|l| l.0 == code)
        .map_or_else(|| code.to_string(), |l| l.1.to_string())
}

/// Une activation touche encore aujourd'hui ou l'avenir.
pub fn en_cours_ou_a_venir(a: &ActivationContinuite, jour: NaiveDate) -> bool {
    a.desactivee_le.is_none() && a.fin.is_none_or(|f| f >= jour)
}

/// La date saisie `AAAA-MM-JJ`.
pub fn lire_jour(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

/// La fin facultative d'une activation : vide, ou un jour qui ne précède pas le début.
pub fn lire_fin(texte: &str, debut: NaiveDate) -> Result<Option<NaiveDate>, &'static str> {
    if texte.trim().is_empty() {
        return Ok(None);
    }
    match lire_jour(texte) {
        Some(f) if f >= debut => Ok(Some(f)),
        Some(_) => Err("La fin précède le début."),
        None => Err("Date de fin illisible."),
    }
}

pub fn phrase_periode(a: &ActivationContinuite) -> String {
    let jour = |j: NaiveDate| j.format("%d/%m/%Y").to_string();
    match a.fin {
        Some(f) if f == a.debut => format!("le {}", jour(a.debut)),
        Some(f) => format!("du {} au {}", jour(a.debut), jour(f)),
        None => format!("depuis le {}, sans date de fin", jour(a.debut)),
    }
}

pub fn phrase_classe(l: &LigneClasseContinuite) -> String {
    format!(
        "{} : {} élèves joints sur {}, {} sans contact cette semaine",
        l.classe, l.contactes, l.effectif, l.non_joints
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn j(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 3, d).unwrap()
    }

    #[test]
    fn une_activation_terminee_ou_desactivee_ne_compte_plus() {
        let mut a = ActivationContinuite {
            id: Uuid::nil(),
            scenario_type: "distance_totale".into(),
            motif_code: "intemperies".into(),
            debut: j(1),
            fin: Some(j(3)),
            desactivee_le: None,
        };
        assert!(en_cours_ou_a_venir(&a, j(3)));
        assert!(!en_cours_ou_a_venir(&a, j(4)));
        a.fin = None;
        assert!(en_cours_ou_a_venir(&a, j(30)));
        a.desactivee_le = Some(chrono::Utc::now());
        assert!(!en_cours_ou_a_venir(&a, j(2)));
    }

    #[test]
    fn la_fin_est_vide_ou_apres_le_debut() {
        assert_eq!(lire_fin("", j(2)), Ok(None));
        assert_eq!(lire_fin("2027-03-05", j(2)), Ok(Some(j(5))));
        assert!(lire_fin("2027-03-01", j(2)).is_err());
        assert!(lire_fin("demain", j(2)).is_err());
    }
}
