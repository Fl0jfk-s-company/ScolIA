//! Logique d'écran pure des réunions, accompagnants et reprise (sans Leptos ni réseau), testée en natif.

use chrono::{NaiveDate, NaiveTime};
use ent_web_api::PlageInclusion;
use serde_json::{json, Value};
use uuid::Uuid;

pub const NATURES: [(&str, &str); 4] = [
    ("ess", "Équipe de suivi de la scolarisation"),
    ("equipe_educative", "Équipe éducative"),
    ("suivi", "Réunion de suivi"),
    ("bilan", "Bilan"),
];
pub const QUALITES_AGENT: [(&str, &str); 8] = [
    ("professeur", "Professeur"),
    ("aesh", "AESH"),
    ("enseignant_referent", "Enseignant référent"),
    ("cpe", "CPE"),
    ("infirmiere", "Infirmière"),
    ("psychologue", "Psychologue"),
    ("direction", "Direction"),
    ("autre", "Autre"),
];
pub const MOTIFS_ANNULATION: [(&str, &str); 4] = [
    ("indisponibilite", "Indisponibilité"),
    ("famille_absente", "Famille absente"),
    ("sans_objet", "Sans objet"),
    ("autre", "Autre"),
];
pub const TYPES: [(&str, &str); 3] = [
    ("individuelle", "Individuelle"),
    ("mutualisee", "Mutualisée"),
    ("collective", "Collective"),
];
pub const MOTIFS_FIN: [(&str, &str); 5] = [
    ("fin_notification", "Fin de la notification"),
    ("depart_eleve", "Départ de l'élève"),
    ("changement_accompagnant", "Changement d'accompagnant"),
    ("fin_mission", "Fin de mission"),
    ("autre", "Autre"),
];
pub const JOURS: [(&str, &str); 6] = [
    ("1", "Lundi"),
    ("2", "Mardi"),
    ("3", "Mercredi"),
    ("4", "Jeudi"),
    ("5", "Vendredi"),
    ("6", "Samedi"),
];
pub const NATURES_PLAGE: [(&str, &str); 2] =
    [("cours", "Cours"), ("pause_meridienne", "Pause méridienne")];

fn libelle(liste: &[(&str, &'static str)], code: &str) -> &'static str {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("—")
}

pub fn libelle_nature(c: &str) -> &'static str {
    libelle(&NATURES, c)
}

pub fn libelle_qualite(c: &str) -> &'static str {
    match c {
        "famille" => "Famille",
        "eleve" => "Élève",
        autre => libelle(&QUALITES_AGENT, autre),
    }
}

pub fn libelle_type(c: &str) -> &'static str {
    libelle(&TYPES, c)
}

pub fn libelle_statut(c: &str) -> &'static str {
    match c {
        "planifiee" => "Planifiée",
        "tenue" => "Tenue",
        "annulee" => "Annulée",
        _ => "—",
    }
}

pub fn libelle_kind_ancien(c: &str) -> &'static str {
    match c {
        "pap" => "PAP",
        "pps" => "PPS",
        "ppre" => "PPRE",
        _ => "Dispositif",
    }
}

pub fn libelle_decision(decision: &str, mesure: Option<&str>) -> String {
    let base = match decision {
        "mesure_ajoutee" => "Mesure ajoutée",
        "mesure_retiree" => "Mesure retirée",
        "demande_mdph" => "Demande à la MDPH",
        "orientation" => "Orientation",
        _ => "Autre décision",
    };
    match mesure {
        Some(m) => format!("{base} : {m}"),
        None => base.to_string(),
    }
}

pub fn libelle_jour(jour: NaiveDate, heure: Option<NaiveTime>) -> String {
    let d = jour.format("%d/%m/%Y");
    match heure {
        Some(h) => format!("{d} à {}", h.format("%H:%M")),
        None => d.to_string(),
    }
}

/// Heure d'un champ `time` (`HH:MM`) au format attendu par le serveur.
pub fn heure_saisie(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

/// Heures par semaine saisies (« 12 », « 7,5 ») en minutes, de 0 à 60 h.
pub fn minutes(s: &str) -> Option<i32> {
    let h: f64 = s.trim().replace(',', ".").parse().ok()?;
    (0.0..=60.0).contains(&h).then(|| (h * 60.0).round() as i32)
}

/// Corps d'une convocation : `a:<agent>`, `f:<compte famille>`, `e:<compte élève>`, ou un nom extérieur.
pub fn convoque(qui: &str, qualite: &str, externe: &str) -> Option<Value> {
    let externe = externe.trim();
    let Some((genre, id)) = qui.split_once(':') else {
        return (!externe.is_empty())
            .then(|| json!({ "qualite": qualite, "nom_externe": externe }));
    };
    let id: Uuid = id.parse().ok()?;
    match genre {
        "a" => Some(json!({ "qualite": qualite, "agent_id": id })),
        "f" => Some(json!({ "qualite": "famille", "user_id": id })),
        "e" => Some(json!({ "qualite": "eleve", "user_id": id })),
        _ => None,
    }
}

pub fn plage(nature: &str, jour: &str, debut: &str, fin: &str) -> Option<PlageInclusion> {
    let (debut, fin) = (heure_saisie(debut)?, heure_saisie(fin)?);
    (fin > debut).then(|| PlageInclusion {
        nature: nature.to_string(),
        jour_semaine: jour.parse().unwrap_or(1),
        debut,
        fin,
    })
}

pub fn phrase_plage(nature: &str, jour: i16, debut: NaiveTime, fin: NaiveTime) -> String {
    format!(
        "{} de {} à {} ({})",
        libelle(&JOURS, &jour.to_string()),
        debut.format("%H:%M"),
        fin.format("%H:%M"),
        libelle(&NATURES_PLAGE, nature)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_et_plages() {
        assert_eq!(minutes("7,5"), Some(450));
        assert_eq!(minutes("61"), None);
        assert!(plage("cours", "1", "10:00", "09:00").is_none());
        assert!(plage("cours", "1", "08:00", "09:00").is_some());
    }

    #[test]
    fn convocation() {
        assert!(convoque("", "autre", "  ").is_none());
        assert_eq!(
            convoque("", "autre", "Mme D").unwrap()["nom_externe"],
            "Mme D"
        );
        let id = "00000000-0000-0000-0000-000000000001";
        assert_eq!(
            convoque(&format!("f:{id}"), "professeur", "").unwrap()["qualite"],
            "famille"
        );
    }
}
