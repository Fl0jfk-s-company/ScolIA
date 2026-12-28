//! Socle 36, lot SO12 : reprise des signalements « bien-être » de l'application actuelle.
//!
//! Le fichier est lu **sur le poste** du psychologue (ce module est compilé dans la page) : le contenu d'un signalement
//! n'est jamais envoyé au serveur. Seuls partent l'identifiant d'origine, la décision, et, pour une transmission, le
//! texte que le psychologue rédige lui-même. La structure lue est celle qu'écrit l'application actuelle.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Taille maximale d'un fichier lu.
pub const FICHIER_MAX: usize = 2_000_000;
/// Nombre maximal de signalements traités en une fois.
pub const SIGNALEMENTS_MAX: usize = 500;

/// Un signalement tel que lu dans le fichier. Le résumé a été produit par une IA : il n'est jamais repris d'office.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SignalementLu {
    pub id: String,
    #[serde(rename = "createdAt")]
    pub cree_le: String,
    #[serde(default)]
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub complement: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub status: String,
    #[serde(default, rename = "referentNote")]
    pub note_referent: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Export {
    Liste(Vec<SignalementLu>),
    Un(Box<SignalementLu>),
}

/// Lit un fichier de signalement (un objet) ou une liste. Refuse l'index, qui n'a aucun contenu.
pub fn lire_export(contenu: &str) -> Result<Vec<SignalementLu>, String> {
    if contenu.len() > FICHIER_MAX {
        return Err("Fichier trop gros (2 Mo au plus).".into());
    }
    let lus = match serde_json::from_str::<Export>(contenu.trim_start_matches('\u{feff}')) {
        Ok(Export::Liste(l)) => l,
        Ok(Export::Un(s)) => vec![*s],
        Err(_) => return Err("Ce fichier n'est pas un signalement exporté.".into()),
    };
    if lus
        .iter()
        .any(|s| s.id.trim().is_empty() || s.id.chars().count() > 120)
    {
        return Err("Un signalement n'a pas d'identifiant utilisable.".into());
    }
    if !lus.is_empty() && lus.iter().all(|s| s.summary.is_none()) {
        return Err(
            "C'est l'index des signalements : choisissez les fichiers be-… qui l'accompagnent."
                .into(),
        );
    }
    Ok(lus)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OuvertureBody {
    /// Identifiants d'origine des signalements lus sur le poste.
    pub origines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionLue {
    pub origine_id: String,
    pub decision: String,
    pub motif_code: Option<String>,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionBody {
    pub origine_id: String,
    pub choix: Choix,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Choix {
    /// Recodé par le psychologue en préoccupation, avec son propre texte.
    Preoccupation {
        eleve_id: Uuid,
        /// `psy` (lui-même) ou `protection` (la cellule).
        destinataire_cercle: String,
        #[serde(default)]
        danger_immediat: bool,
        texte: String,
    },
    SansSuite {
        motif_code: String,
    },
}

/// Réponse à une décision. `personne_prevenue` à faux : la préoccupation est enregistrée mais personne ne pourra l'ouvrir
/// (ou, en cas de danger immédiat, personne n'a été averti) ; le psychologue est renvoyé vers le 119.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionRendue {
    pub personne_prevenue: Option<bool>,
}

pub const MOTIFS: [(&str, &str); 4] = [
    ("sans_objet", "Sans objet"),
    ("deja_traite", "Déjà traité"),
    ("doublon", "Doublon"),
    ("autre", "Autre"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DestructionBody {
    pub nombre: i32,
    pub detruit_le: chrono::NaiveDate,
    /// Qui a décidé la destruction.
    pub decide_par: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanReprise {
    pub transmis: i64,
    pub sans_suite: i64,
    pub destructions: Vec<Destruction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Destruction {
    pub nombre: i32,
    pub detruit_le: chrono::NaiveDate,
    pub decide_par: String,
    pub consigne_le: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // Données inventées.
    const UN: &str = r#"{"id":"be-1-ab","createdAt":"2026-01-02T10:00:00Z","prenom":"Alex","classe":"4B",
        "summary":"Résumé inventé.","categories":["stress"],"severity":"high","status":"nouveau","retentionExpiresAt":"x"}"#;

    #[test]
    fn lit_un_objet_ou_une_liste() {
        assert_eq!(lire_export(UN).unwrap().len(), 1);
        let liste = format!("[{UN}]");
        assert_eq!(lire_export(&liste).unwrap()[0].severity, "high");
    }

    #[test]
    fn refuse_l_index_et_le_reste() {
        let index = r#"[{"id":"be-1-ab","createdAt":"2026-01-02T10:00:00Z","prenom":"Alex","severity":"low","status":"nouveau","categories":[]}]"#;
        assert!(lire_export(index).unwrap_err().contains("index"));
        assert!(lire_export("pas du json").is_err());
        assert!(lire_export(r#"{"id":"","createdAt":"x","summary":"y"}"#).is_err());
    }
}
