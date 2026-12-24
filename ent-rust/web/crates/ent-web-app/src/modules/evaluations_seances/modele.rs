//! Logique d'écran pure des séances de rattrapage, sujets et accompagnement (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : les droits (organisateur, surveillant, professeur du cours, AESH), la visibilité d'un sujet
//! de rattrapage (le jour même seulement) et des aménagements (module santé) sont décidés par le serveur. **Aucune note
//! ni statut de résultat** n'existe dans ces écrans : le surveillant constate seulement « composé » ou « absent ».

use chrono::{NaiveDate, NaiveTime};
use ent_types::evaluations_v4b::{
    AnnulerSeanceBody, ConstaterBody, CreerSeanceRattrapageBody, DeposerSujetBody, InscrireBody,
    SeanceRattrapageDto,
};
use uuid::Uuid;

pub const MOTIF_MIN: usize = 3;
pub const MOTIF_MAX: usize = 500;

/// Genres de sujet proposés (catalogue fermé du serveur).
pub const GENRES: [(&str, &str); 3] = [
    ("commun", "Sujet de l'évaluation"),
    ("adapte", "Sujet adapté pour des élèves"),
    ("rattrapage", "Sujet de rattrapage"),
];

pub fn libelle_etat(code: &str) -> String {
    match code {
        "prevue" => "Prévue",
        "annulee" => "Annulée",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_constat(code: Option<&str>) -> String {
    match code {
        Some("compose") => "Composé, à corriger",
        Some("absent") => "Absent",
        Some(autre) => return autre.to_string(),
        None => "Pas encore constaté",
    }
    .to_string()
}

pub fn libelle_genre(code: &str) -> String {
    GENRES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

fn texte(v: &str) -> Option<String> {
    let t = v.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn heure(valeur: &str, nom: &str) -> Result<NaiveTime, String> {
    let v = valeur.trim();
    NaiveTime::parse_from_str(v, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(v, "%H:%M:%S"))
        .map_err(|_| format!("{nom} : heure invalide."))
}

pub fn corps_seance(
    jour: &str,
    debut: &str,
    fin: &str,
    lieu: &str,
) -> Result<CreerSeanceRattrapageBody, String> {
    let jour = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Jour : date invalide.".to_string())?;
    let (debut, fin) = (heure(debut, "Début")?, heure(fin, "Fin")?);
    if fin <= debut {
        return Err("La fin doit suivre le début.".to_string());
    }
    Ok(CreerSeanceRattrapageBody {
        jour,
        debut,
        fin,
        lieu: texte(lieu),
        surveillant_user_id: None,
    })
}

pub fn corps_annulation(version: i32, motif: &str) -> Result<AnnulerSeanceBody, String> {
    let m = motif.trim();
    let n = m.chars().count();
    if !(MOTIF_MIN..=MOTIF_MAX).contains(&n) {
        return Err(format!(
            "Le motif doit faire entre {MOTIF_MIN} et {MOTIF_MAX} caractères."
        ));
    }
    Ok(AnnulerSeanceBody {
        version_attendue: version,
        motif: m.to_string(),
    })
}

pub fn corps_inscription(rattrapage: Uuid) -> InscrireBody {
    InscrireBody {
        rattrapages: vec![rattrapage],
    }
}

/// Constat du surveillant : `compose` ou `absent`, rien d'autre.
pub fn corps_constat(code: &str) -> Result<ConstaterBody, String> {
    match code {
        "compose" | "absent" => Ok(ConstaterBody {
            constat: code.to_string(),
        }),
        _ => Err("Constat inconnu.".to_string()),
    }
}

/// Un séance qu'on peut encore remplir ou constater.
pub fn est_prevue(s: &SeanceRattrapageDto) -> bool {
    s.etat == "prevue"
}

/// Un sujet adapté vise au moins un élève ; un autre genre n'en vise aucun (le serveur contrôle le public).
pub fn corps_sujet(
    genre: &str,
    eleves: &[Uuid],
    nom: &str,
    mime: &str,
    contenu_base64: String,
) -> Result<DeposerSujetBody, String> {
    if !GENRES.iter().any(|(c, _)| *c == genre) {
        return Err("Choisissez le genre de sujet.".to_string());
    }
    if genre == "adapte" && eleves.is_empty() {
        return Err("Un sujet adapté vise au moins un élève.".to_string());
    }
    Ok(DeposerSujetBody {
        genre: genre.to_string(),
        eleves: if genre == "adapte" {
            eleves.to_vec()
        } else {
            Vec::new()
        },
        nom: nom.to_string(),
        mime_type: mime.to_string(),
        contenu_base64,
    })
}

/// « Lundi 14 : 10:30 – 12:00 · salle 12 ».
pub fn phrase_horaire(debut: NaiveTime, fin: NaiveTime, lieu: Option<&str>) -> String {
    let base = format!("{} – {}", debut.format("%H:%M"), fin.format("%H:%M"));
    match lieu.map(str::trim).filter(|l| !l.is_empty()) {
        Some(l) => format!("{base} · {l}"),
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seance_valide_et_refus() {
        let b = corps_seance("2026-12-14", "10:30", "12:00", " B2 ").unwrap();
        assert_eq!(b.lieu.as_deref(), Some("B2"));
        assert!(b.surveillant_user_id.is_none());
        assert!(corps_seance("demain", "10:30", "12:00", "").is_err());
        assert!(corps_seance("2026-12-14", "12:00", "10:30", "").is_err());
        assert!(corps_seance("2026-12-14", "10h", "12:00", "").is_err());
        assert_eq!(
            corps_seance("2026-12-14", "10:30:00", "12:00:00", "")
                .unwrap()
                .lieu,
            None
        );
    }

    #[test]
    fn annulation_motivee() {
        assert!(corps_annulation(1, "ab").is_err());
        assert_eq!(
            corps_annulation(2, " Salle indisponible ").unwrap().motif,
            "Salle indisponible"
        );
        assert!(corps_annulation(1, &"é".repeat(501)).is_err());
    }

    #[test]
    fn constat_ferme() {
        assert!(corps_constat("compose").is_ok());
        assert!(corps_constat("absent").is_ok());
        assert!(corps_constat("zero").is_err());
        assert_eq!(libelle_constat(None), "Pas encore constaté");
        assert_eq!(libelle_constat(Some("compose")), "Composé, à corriger");
    }

    #[test]
    fn sujet_adapte_vise_des_eleves() {
        let e = [Uuid::from_u128(1)];
        assert!(corps_sujet("adapte", &[], "a.pdf", "application/pdf", "AA".into()).is_err());
        assert!(corps_sujet("inconnu", &e, "a.pdf", "application/pdf", "AA".into()).is_err());
        let b = corps_sujet("adapte", &e, "a.pdf", "application/pdf", "AA".into()).unwrap();
        assert_eq!(b.eleves.len(), 1);
        // un autre genre ne vise aucun élève, même si la sélection en contient.
        let c = corps_sujet("commun", &e, "a.pdf", "application/pdf", "AA".into()).unwrap();
        assert!(c.eleves.is_empty());
    }

    #[test]
    fn horaire_lisible() {
        let (d, f) = (
            NaiveTime::from_hms_opt(10, 30, 0).unwrap(),
            NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
        );
        assert_eq!(phrase_horaire(d, f, Some("B2")), "10:30 – 12:00 · B2");
        assert_eq!(phrase_horaire(d, f, None), "10:30 – 12:00");
        assert_eq!(libelle_genre("adapte"), "Sujet adapté pour des élèves");
    }
}
