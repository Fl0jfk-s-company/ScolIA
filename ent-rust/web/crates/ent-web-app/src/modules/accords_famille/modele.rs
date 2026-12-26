//! Règles pures de l'écran des autorisations : jamais d'accord par défaut.

use ent_web_api::MonAccordFamille;

/// Valeur de départ d'un choix : ma décision connue, vide si jamais décidé ou à renouveler.
pub fn choix_initial(ma_decision: Option<bool>, a_renouveler: bool) -> &'static str {
    match ma_decision {
        Some(true) if !a_renouveler => "oui",
        Some(false) if !a_renouveler => "non",
        _ => "",
    }
}

/// Les décisions à envoyer : `None` tant qu'un usage n'a pas de réponse explicite.
pub fn decisions(accord: &MonAccordFamille, choix: &[String]) -> Option<Vec<(String, bool)>> {
    if accord.usages.is_empty() || choix.len() != accord.usages.len() {
        return None;
    }
    accord
        .usages
        .iter()
        .zip(choix)
        .map(|(u, c)| match c.as_str() {
            "oui" => Some((u.code.clone(), true)),
            "non" => Some((u.code.clone(), false)),
            _ => None,
        })
        .collect()
}

pub fn etat(accord: &MonAccordFamille) -> &'static str {
    if accord
        .usages
        .iter()
        .any(|u| u.ma_decision.is_none() || u.a_renouveler)
    {
        "À décider"
    } else {
        "Répondu"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::MonUsageAccord;

    fn usage(code: &str, ma_decision: Option<bool>) -> MonUsageAccord {
        MonUsageAccord {
            code: code.into(),
            libelle: code.into(),
            ma_decision,
            a_renouveler: false,
        }
    }

    #[test]
    fn jamais_d_accord_par_defaut() {
        assert_eq!(choix_initial(None, false), "");
        assert_eq!(choix_initial(Some(true), true), "");
        assert_eq!(choix_initial(Some(false), false), "non");
        let a = MonAccordFamille {
            objet_code: "sortie_internat".into(),
            libelle: "Sorties".into(),
            texte: String::new(),
            usages: vec![usage("mercredi", None), usage("soiree", Some(true))],
        };
        assert_eq!(etat(&a), "À décider");
        assert_eq!(decisions(&a, &["oui".into(), String::new()]), None);
        assert_eq!(
            decisions(&a, &["oui".into(), "non".into()]),
            Some(vec![("mercredi".into(), true), ("soiree".into(), false)])
        );
    }
}
