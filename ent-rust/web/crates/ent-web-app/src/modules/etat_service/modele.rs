//! Phrases de l'état du service, sans vue.

use chrono::{DateTime, Utc};
use ent_types::etat_service::Incident;
use ent_web_ui::Niveau;

use crate::noyau::temps::date_heure_phrase;

pub fn niveau_bandeau(panne: bool) -> Niveau {
    if panne {
        Niveau::Erreur
    } else {
        Niveau::Avertissement
    }
}

pub fn phrase_generale(en_cours: &[Incident]) -> (Niveau, &'static str) {
    if en_cours.is_empty() {
        (Niveau::Succes, "Tout fonctionne.")
    } else if en_cours.iter().any(|i| i.gravite == "panne") {
        (
            Niveau::Erreur,
            "Une panne est en cours. L'équipe ScolIA y travaille.",
        )
    } else {
        (
            Niveau::Avertissement,
            "Un incident est en cours. L'ENT reste utilisable.",
        )
    }
}

pub fn duree(debut: DateTime<Utc>, fin: Option<DateTime<Utc>>) -> String {
    match fin {
        None => format!("Depuis le {}", date_heure_phrase(debut)),
        Some(f) => format!(
            "Du {} au {}",
            date_heure_phrase(debut),
            date_heure_phrase(f)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_phrase_suit_le_plus_grave() {
        let i = |g: &str| Incident {
            id: uuid::Uuid::nil(),
            titre: "x".into(),
            composant: "web".into(),
            gravite: g.into(),
            debut_le: DateTime::UNIX_EPOCH,
            fin_le: None,
            compte_rendu: None,
            donnees_touchees: false,
            points: Vec::new(),
        };
        assert_eq!(phrase_generale(&[]).1, "Tout fonctionne.");
        assert!(phrase_generale(&[i("info")]).1.contains("reste utilisable"));
        assert!(phrase_generale(&[i("info"), i("panne")])
            .1
            .contains("panne"));
        assert!(duree(DateTime::UNIX_EPOCH, None).starts_with("Depuis"));
        assert!(duree(DateTime::UNIX_EPOCH, Some(DateTime::UNIX_EPOCH)).contains(" au "));
    }
}
