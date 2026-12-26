//! Tableau de l'école : libellés purs, testés sans navigateur.

use ent_types::ecole::ClasseTableauDto;
use ent_web_ui::TonEtat;

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "fait" => "Fait",
        "en_cours" => "En cours",
        "a_faire" => "À faire",
        "en_retard" => "En retard",
        "sans_classe" => "Pas de classe",
        _ => "Inconnu",
    }
}

pub fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "fait" => TonEtat::Ok,
        "en_retard" => TonEtat::Mal,
        "en_cours" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Nombre d'appels en retard, les deux demi-journées comprises.
pub fn resume_retards(classes: &[ClasseTableauDto]) -> String {
    let n = classes
        .iter()
        .flat_map(|c| [&c.matin, &c.apres_midi])
        .filter(|e| *e == "en_retard")
        .count();
    match n {
        0 => "Aucun appel en retard.".to_string(),
        1 => "1 appel en retard.".to_string(),
        n => format!("{n} appels en retard."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn retards_comptes_sur_les_deux_demi_journees() {
        let c = |m: &str, a: &str| ClasseTableauDto {
            classe_id: Uuid::nil(),
            libelle: "CP".into(),
            effectif: 20,
            matin: m.into(),
            apres_midi: a.into(),
        };
        assert_eq!(
            resume_retards(&[c("fait", "a_faire")]),
            "Aucun appel en retard."
        );
        assert_eq!(
            resume_retards(&[c("en_retard", "a_faire")]),
            "1 appel en retard."
        );
        assert_eq!(
            resume_retards(&[c("en_retard", "en_retard"), c("fait", "en_retard")]),
            "3 appels en retard."
        );
        assert_eq!(libelle_etat("a_faire"), "À faire");
    }
}
