//! Ordres de mission et réunion d'information des parents (socle 42). **Aucune règle métier** : droits, états de la
//! sortie (autorisée, prête, en cours), date de réunion antérieure au départ : serveur. Le modèle compose la saisie,
//! ordonne les documents (le plus récent fait foi) et formule les phrases.

use chrono::{DateTime, Utc};
use ent_web_api::{DocumentAdulteDto, ReunionDto};

use super::modele_terrain::lire_heure_locale;
use crate::noyau::temps::{a_paris, date_heure_paris};

pub const LIEU_MAX: usize = 300;
pub const PRISE_EN_CHARGE_MAX: usize = 300;

/// Prise en charge des frais (facultative) : vide = non précisée.
pub fn composer_prise_en_charge(saisie: &str) -> Result<Option<String>, String> {
    let t = saisie.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if t.chars().count() > PRISE_EN_CHARGE_MAX {
        return Err(format!(
            "La prise en charge est trop longue ({PRISE_EN_CHARGE_MAX} caractères au plus)."
        ));
    }
    Ok(Some(t.to_string()))
}

pub fn phrase_emission(nb_documents_existants: usize) -> String {
    if nb_documents_existants == 0 {
        "Émettre l'ordre de mission et l'autorisation écrite de chaque adulte de la sortie. Cet acte engage la direction.".into()
    } else {
        "Des documents existent déjà : une réémission en ajoute de nouveaux (le plus récent fait foi, les précédents restent au dossier).".into()
    }
}

/// Document trié du plus récent au plus ancien ; `actuel` = le plus récent de son type pour son adulte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneDocument {
    pub document: DocumentAdulteDto,
    pub actuel: bool,
}

pub fn ordonner_documents(mut docs: Vec<DocumentAdulteDto>) -> Vec<LigneDocument> {
    docs.sort_by_key(|a| std::cmp::Reverse(a.emis_le));
    let mut vus: Vec<(uuid::Uuid, String)> = Vec::new();
    docs.into_iter()
        .map(|d| {
            let cle = (d.personne_id, d.type_.clone());
            let actuel = !vus.contains(&cle);
            if actuel {
                vus.push(cle);
            }
            LigneDocument {
                document: d,
                actuel,
            }
        })
        .collect()
}

pub fn libelle_type_document(code: &str) -> &'static str {
    match code {
        "ordre_mission" => "Ordre de mission",
        "autorisation_ecrite" | "autorisation_adulte" => "Autorisation écrite",
        _ => "Document",
    }
}

pub fn libelle_document(l: &LigneDocument) -> String {
    let d = &l.document;
    let suite = if l.actuel { "" } else { " (remplacé)" };
    format!(
        "{} : {}, émis le {}{suite}",
        libelle_type_document(&d.type_),
        d.nom,
        date_heure_paris(d.emis_le)
    )
}

/// Nom de fichier proposé : caractères sûrs, extension `.pdf`.
pub fn nom_fichier(nom: &str) -> String {
    let net: String = nom
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let net = net.trim_matches(|c| c == '-' || c == '.');
    let base = if net.is_empty() { "ordre-mission" } else { net };
    if base.to_lowercase().ends_with(".pdf") {
        base.to_string()
    } else {
        format!("{base}.pdf")
    }
}

/// Saisie de la réunion : `datetime-local` (heure de Paris) et lieu.
pub fn composer_reunion(date_heure: &str, lieu: &str) -> Result<(DateTime<Utc>, String), String> {
    let Some(quand) = lire_heure_locale(date_heure) else {
        return Err("Saisissez la date et l'heure de la réunion.".into());
    };
    let lieu = lieu.trim();
    if lieu.is_empty() {
        return Err("Indiquez le lieu de la réunion.".into());
    }
    if lieu.chars().count() > LIEU_MAX {
        return Err(format!(
            "Le lieu est trop long ({LIEU_MAX} caractères au plus)."
        ));
    }
    Ok((quand, lieu.to_string()))
}

/// Valeur d'un champ `datetime-local` (heure de Paris) pour préremplir un déplacement.
pub fn valeur_champ(quand: DateTime<Utc>) -> String {
    a_paris(quand).format("%Y-%m-%dT%H:%M").to_string()
}

pub fn phrase_reunion(r: &ReunionDto) -> String {
    let deplacee = if r.version > 1 {
        " (déjà déplacée)"
    } else {
        ""
    };
    format!("{}, {}{deplacee}", date_heure_paris(r.planifiee_le), r.lieu)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use uuid::Uuid;

    fn doc(n: u128, perso: u128, type_: &str, jour: u32) -> DocumentAdulteDto {
        DocumentAdulteDto {
            id: Uuid::from_u128(n),
            type_: type_.to_string(),
            nom: format!("doc-{n}.pdf"),
            personne_id: Uuid::from_u128(perso),
            sha256: "x".into(),
            emis_le: Utc.with_ymd_and_hms(2026, 3, jour, 9, 0, 0).unwrap(),
        }
    }

    #[test]
    fn prise_en_charge_facultative_et_bornee() {
        assert_eq!(composer_prise_en_charge("  "), Ok(None));
        assert_eq!(
            composer_prise_en_charge(" repas "),
            Ok(Some("repas".into()))
        );
        assert!(composer_prise_en_charge(&"a".repeat(301)).is_err());
    }

    #[test]
    fn le_plus_recent_fait_foi_par_adulte_et_par_type() {
        let l = ordonner_documents(vec![
            doc(1, 7, "ordre_mission", 1),
            doc(2, 7, "ordre_mission", 5),
            doc(3, 8, "ordre_mission", 2),
            doc(4, 7, "autorisation_ecrite", 1),
        ]);
        let etat: Vec<(u128, bool)> = l
            .iter()
            .map(|x| (x.document.id.as_u128(), x.actuel))
            .collect();
        assert_eq!(etat, vec![(2, true), (3, true), (1, false), (4, true)]);
        assert!(libelle_document(&l[2]).contains("(remplacé)"));
        assert!(!libelle_document(&l[0]).contains("(remplacé)"));
    }

    #[test]
    fn nom_de_fichier_sur() {
        assert_eq!(
            nom_fichier("Ordre mission / Léa.pdf"),
            "Ordre-mission---Léa.pdf"
        );
        assert_eq!(nom_fichier("../.."), "ordre-mission.pdf");
        assert_eq!(nom_fichier("abc"), "abc.pdf");
    }

    #[test]
    fn reunion_exige_date_et_lieu() {
        assert!(composer_reunion("", "salle 1").is_err());
        assert!(composer_reunion("2026-03-01T18:00", "  ").is_err());
        assert!(composer_reunion("2026-03-01T18:00", &"a".repeat(301)).is_err());
        let (q, l) = composer_reunion("2026-03-01T18:00", " Salle des fêtes ").unwrap();
        assert_eq!(l, "Salle des fêtes");
        assert_eq!(valeur_champ(q), "2026-03-01T18:00");
    }

    #[test]
    fn phrase_de_reunion_dit_le_deplacement() {
        let mut r = ReunionDto {
            planifiee_le: Utc.with_ymd_and_hms(2026, 3, 1, 17, 0, 0).unwrap(),
            lieu: "Salle 1".into(),
            modifie_le: Utc::now(),
            version: 1,
        };
        assert!(!phrase_reunion(&r).contains("déplacée"));
        r.version = 2;
        assert!(phrase_reunion(&r).contains("déjà déplacée"));
    }

    #[test]
    fn emission_dit_la_reemission() {
        assert!(phrase_emission(0).contains("engage"));
        assert!(phrase_emission(3).contains("réémission"));
    }
}
