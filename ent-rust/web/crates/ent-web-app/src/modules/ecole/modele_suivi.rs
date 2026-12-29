//! Cahier journal, livret, ONDE et liste communale (socle 50, E50-2 à E50-6) : libellés et contrôles
//! purs, testés sans navigateur. Les règles (domaines par cycle, droits, visa) restent au serveur.

use chrono::{Datelike, NaiveDate};
use ent_web_api::{EntreeCahierJournalSaisieApi, LivretPeriodeApi, PositionLivretApi};

pub fn libelle_domaine(code: &str) -> &'static str {
    match code {
        "langage" => "Langage",
        "francais" => "Français",
        "mathematiques" => "Mathématiques",
        "langues_vivantes" => "Langues vivantes",
        "eps" => "Éducation physique et sportive",
        "arts" => "Arts",
        "emc" => "Enseignement moral et civique",
        "sciences" => "Sciences",
        "histoire_geographie" => "Histoire et géographie",
        "explorer_le_monde" => "Explorer le monde",
        "numerique" => "Numérique",
        "vie_de_classe" => "Vie de classe",
        _ => "Autre",
    }
}

/// Codes de domaine du cahier journal, dans l'ordre du serveur.
pub const DOMAINES: [&str; 13] = [
    "langage",
    "francais",
    "mathematiques",
    "langues_vivantes",
    "eps",
    "arts",
    "emc",
    "sciences",
    "histoire_geographie",
    "explorer_le_monde",
    "numerique",
    "vie_de_classe",
    "autre",
];

pub const MAITRISES: [(&str, &str); 4] = [
    ("non_atteints", "Objectifs non atteints"),
    ("partiellement_atteints", "Partiellement atteints"),
    ("atteints", "Objectifs atteints"),
    ("depasses", "Objectifs dépassés"),
];

pub const PERIODES: [(&str, &str); 6] = [
    ("T1", "Trimestre 1"),
    ("T2", "Trimestre 2"),
    ("T3", "Trimestre 3"),
    ("S1", "Semestre 1"),
    ("S2", "Semestre 2"),
    ("BF", "Bilan de fin de cycle"),
];

pub fn libelle_maitrise(code: &str) -> &'static str {
    MAITRISES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Non renseigné")
}

pub const CONTENU_MAX: usize = 2000;
pub const APPRECIATION_MAX: usize = 600;

/// Entrée en cours d'édition du cahier journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntreeEdition {
    pub demi_journee: String,
    pub domaine: String,
    pub contenu: String,
}

/// Entrées à envoyer : les lignes vides sont ignorées ; un contenu trop long est refusé avec un message clair.
pub fn entrees_a_envoyer(
    lignes: &[EntreeEdition],
) -> Result<Vec<EntreeCahierJournalSaisieApi>, String> {
    let mut v = Vec::new();
    for (i, l) in lignes.iter().enumerate() {
        let c = l.contenu.trim();
        if c.is_empty() {
            continue;
        }
        if c.chars().count() > CONTENU_MAX {
            return Err(format!(
                "Ligne {} : {CONTENU_MAX} caractères au plus.",
                i + 1
            ));
        }
        v.push(EntreeCahierJournalSaisieApi {
            demi_journee: l.demi_journee.clone(),
            domaine: l.domaine.clone(),
            contenu: c.to_string(),
        });
    }
    Ok(v)
}

/// Positions à envoyer : seuls les domaines pour lesquels une maîtrise est choisie.
pub fn positions_a_envoyer(choix: &[(String, String)]) -> Vec<PositionLivretApi> {
    choix
        .iter()
        .filter(|(_, m)| !m.is_empty())
        .map(|(d, m)| PositionLivretApi {
            domaine: d.clone(),
            maitrise: m.clone(),
        })
        .collect()
}

/// Maîtrise déjà enregistrée d'un domaine (vide si aucune).
pub fn maitrise_de(livret: &LivretPeriodeApi, domaine: &str) -> String {
    livret
        .positions
        .iter()
        .find(|p| p.domaine == domaine)
        .map(|p| p.maitrise.clone())
        .unwrap_or_default()
}

/// Appréciation courte : 1 à 600 caractères utiles.
pub fn appreciation_valide(a: &str) -> bool {
    (1..=APPRECIATION_MAX).contains(&a.trim().chars().count())
}

/// 1er septembre de l'année scolaire en cours : début proposé pour les admissions et radiations ONDE.
pub fn debut_annee_scolaire(jour: NaiveDate) -> NaiveDate {
    let annee = if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    };
    NaiveDate::from_ymd_opt(annee, 9, 1).unwrap_or(jour)
}

pub fn libelle_nature_onde(n: &str) -> &'static str {
    match n {
        "effectifs" => "Effectifs",
        "admissions" => "Admissions",
        "radiations" => "Radiations",
        _ => "Export",
    }
}

pub fn libelle_anomalie_onde(code: &str) -> String {
    format!("Anomalie « {code} »")
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn entrees_vides_ignorees_et_longueur() {
        let l = vec![
            EntreeEdition {
                demi_journee: "matin".into(),
                domaine: "francais".into(),
                contenu: "  Dictée  ".into(),
            },
            EntreeEdition {
                demi_journee: "matin".into(),
                domaine: "arts".into(),
                contenu: "   ".into(),
            },
        ];
        let v = entrees_a_envoyer(&l).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].contenu, "Dictée");
        let long = vec![EntreeEdition {
            demi_journee: "matin".into(),
            domaine: "arts".into(),
            contenu: "x".repeat(2001),
        }];
        assert!(entrees_a_envoyer(&long).unwrap_err().contains("Ligne 1"));
    }

    #[test]
    fn debut_de_l_annee_scolaire() {
        let d = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).unwrap();
        assert_eq!(debut_annee_scolaire(d(2026, 12, 22)), d(2026, 9, 1));
        assert_eq!(debut_annee_scolaire(d(2027, 8, 31)), d(2026, 9, 1));
        assert_eq!(debut_annee_scolaire(d(2027, 9, 1)), d(2027, 9, 1));
    }

    #[test]
    fn positions_et_libelles() {
        let p = positions_a_envoyer(&[
            ("francais".into(), "atteints".into()),
            ("arts".into(), String::new()),
        ]);
        assert_eq!(p.len(), 1);
        assert_eq!(libelle_maitrise("depasses"), "Objectifs dépassés");
        assert_eq!(libelle_maitrise("?"), "Non renseigné");
        assert_eq!(
            libelle_domaine("histoire_geographie"),
            "Histoire et géographie"
        );
        assert_eq!(libelle_domaine("zzz"), "Autre");
        assert!(appreciation_valide("Bon trimestre."));
        assert!(!appreciation_valide("  ") && !appreciation_valide(&"x".repeat(601)));
        assert_eq!(libelle_nature_onde("radiations"), "Radiations");
        let l = LivretPeriodeApi {
            eleve_id: Uuid::nil(),
            annee_id: Uuid::nil(),
            periode: "T1".into(),
            domaines_attendus: vec!["francais".into()],
            positions: vec![PositionLivretApi {
                domaine: "francais".into(),
                maitrise: "atteints".into(),
            }],
            appreciation: None,
            vise: false,
            peut_viser: false,
        };
        assert_eq!(maitrise_de(&l, "francais"), "atteints");
        assert_eq!(maitrise_de(&l, "arts"), "");
    }
}
