//! Volet santé d'une sortie (socle 34 S7, socle 42 V4b) : composition des saisies et phrases lisibles. **Aucune règle
//! métier** : qui voit le volet, qui décide, qui emporte une trousse, les états de la sortie et l'heure d'un geste sont
//! ceux du serveur. **Jamais le diagnostic** : l'écran n'affiche que ce que le serveur rend (libellés d'instruction,
//! natures d'alerte, codes de mesure), sans texte médical libre.

use chrono::{DateTime, Utc};
use ent_types::sante::{
    AlerteSortieDto, DecisionPaiSaisieDto, SecoursSortieDto, SecoursSortieSaisieDto,
    TrousseSortieDto,
};
use uuid::Uuid;

use crate::noyau::temps::date_heure_paris;

/// Mesures de premiers secours (codes du serveur, aucun texte libre).
pub const MESURES: [(&str, &str); 10] = [
    ("repos_allonge", "Repos allongé"),
    ("froid", "Application de froid"),
    ("pansement", "Pansement"),
    ("lavage_plaie", "Lavage de la plaie"),
    ("surveillance", "Surveillance"),
    ("position_laterale", "Position latérale de sécurité"),
    ("sucre", "Resucrage"),
    ("appel_15", "Appel du 15"),
    ("appel_famille", "Appel de la famille"),
    ("appel_infirmiere", "Appel de l'infirmière"),
];

pub const DECISIONS_PAI: [(&str, &str); 3] = [
    ("participe", "Participe"),
    ("participe_sous_conditions", "Participe sous conditions"),
    ("ne_participe_pas", "Ne participe pas"),
];

pub fn libelle_mesure(code: &str) -> &'static str {
    MESURES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Mesure")
}

pub fn libelle_decision_pai(code: &str) -> &'static str {
    DECISIONS_PAI
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("À décider")
}

/// Corps de la saisie d'un premier secours : un élève, au moins une mesure du catalogue.
pub fn composer_secours(
    eleve: Option<Uuid>,
    mesures: &[String],
    famille_prevenue: bool,
    survenu_le: Option<DateTime<Utc>>,
) -> Result<SecoursSortieSaisieDto, String> {
    let eleve_id = eleve.ok_or("Choisissez l'élève.")?;
    if mesures.is_empty() {
        return Err("Indiquez au moins une mesure prise.".into());
    }
    if mesures.iter().any(|m| !MESURES.iter().any(|(c, _)| c == m)) {
        return Err("Mesure inconnue.".into());
    }
    Ok(SecoursSortieSaisieDto {
        eleve_id,
        mesures: mesures.to_vec(),
        survenu_le,
        famille_prevenue,
    })
}

pub fn composer_decision_pai(eleve: Uuid, decision: &str) -> Result<DecisionPaiSaisieDto, String> {
    if !DECISIONS_PAI.iter().any(|(c, _)| *c == decision) {
        return Err("Choisissez la décision.".into());
    }
    Ok(DecisionPaiSaisieDto {
        eleve_id: eleve,
        decision: decision.to_string(),
    })
}

/// Phrase d'une trousse : état, péremption signalée jamais bloquante.
pub fn phrase_trousse(t: &TrousseSortieDto) -> String {
    let etat = match (t.emportee, t.rendue) {
        (_, true) => "rendue",
        (true, false) => "emportée, à rendre",
        _ => "à emporter",
    };
    let mut s = format!("{} {} · {} · {}", t.prenom, t.nom, t.lieu, etat);
    if t.perimee_a_la_sortie {
        s.push_str(" · périmée à la fin de la sortie (à décider, jamais bloquant)");
    }
    s
}

pub fn phrase_alerte(a: &AlerteSortieDto) -> String {
    let d = a
        .decision
        .as_deref()
        .map(libelle_decision_pai)
        .unwrap_or("à décider");
    format!("{} {} : {} — décision : {}", a.prenom, a.nom, a.libelle, d)
}

pub fn phrase_secours(s: &SecoursSortieDto) -> String {
    let m: Vec<&str> = s.mesures.iter().map(|c| libelle_mesure(c)).collect();
    format!(
        "{} · {} {} : {} · famille {}",
        date_heure_paris(s.survenu_le),
        s.prenom,
        s.nom,
        m.join(", "),
        if s.famille_prevenue {
            "prévenue"
        } else {
            "non prévenue"
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn secours_par_codes_seulement() {
        let e = Some(Uuid::from_u128(1));
        assert!(composer_secours(None, &["froid".into()], true, None).is_err());
        assert!(composer_secours(e, &[], true, None).is_err());
        assert!(composer_secours(e, &["il a mal au ventre".into()], true, None).is_err());
        let ok =
            composer_secours(e, &["froid".into(), "appel_famille".into()], true, None).unwrap();
        assert_eq!(ok.mesures.len(), 2);
    }

    #[test]
    fn decision_pai_du_catalogue() {
        assert!(composer_decision_pai(Uuid::nil(), "peut-etre").is_err());
        assert_eq!(
            composer_decision_pai(Uuid::nil(), "ne_participe_pas")
                .unwrap()
                .decision,
            "ne_participe_pas"
        );
    }

    #[test]
    fn phrases_sans_diagnostic() {
        let t = TrousseSortieDto {
            trousse_id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            nom: "Potter".into(),
            prenom: "Harry".into(),
            lieu: "Armoire rouge".into(),
            peremption: None,
            etat: "presente".into(),
            emportee: false,
            rendue: false,
            perimee_a_la_sortie: true,
        };
        let p = phrase_trousse(&t);
        assert!(p.contains("à emporter") && p.contains("jamais bloquant"));
        let a = AlerteSortieDto {
            eleve_id: Uuid::nil(),
            nom: "Potter".into(),
            prenom: "Harry".into(),
            nature: "nuitee_non_prevue".into(),
            libelle: "Consulter l'infirmerie avant le départ.".into(),
            decision: None,
        };
        assert!(phrase_alerte(&a).ends_with("décision : à décider"));
        let s = SecoursSortieDto {
            id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            nom: "Potter".into(),
            prenom: "Harry".into(),
            mesures: vec!["froid".into()],
            survenu_le: Utc.with_ymd_and_hms(2027, 3, 12, 10, 0, 0).unwrap(),
            famille_prevenue: false,
        };
        assert!(
            phrase_secours(&s).contains("Application de froid")
                && phrase_secours(&s).contains("non prévenue")
        );
    }
}
