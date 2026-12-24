//! Logique d'écran pure des alertes précoces (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : les seuils, les règles qui déclenchent une alerte, les droits et la journalisation des
//! consultations sont décidés par le serveur. L'écran montre **les faits** que le serveur donne, jamais un score, et
//! prépare le corps d'une suite humaine (rien n'est automatique).

use ent_types::evaluations_v11::{
    EvolutionMatiereDto, NatureSuite, PoserSuiteBody, PositionAlertes, SeuilsAlertes,
};
use uuid::Uuid;

/// Longueur maximale d'un commentaire de suite (celle du serveur).
pub const COMMENTAIRE_MAX: usize = 500;

pub fn libelle_position(p: PositionAlertes) -> &'static str {
    match p {
        PositionAlertes::Souple => "Souple : moins d'alertes",
        PositionAlertes::Normal => "Normal : seuils de la conception",
        PositionAlertes::Strict => "Strict : plus d'alertes",
    }
}

/// Valeur des options de sélection d'une position.
pub fn code_position(p: PositionAlertes) -> &'static str {
    p.as_str()
}

pub fn libelle_suite(n: NatureSuite) -> &'static str {
    match n {
        NatureSuite::Vue => "Situation vue",
        NatureSuite::EntretienPrevu => "Entretien prévu",
        NatureSuite::EntretienFait => "Entretien fait",
        NatureSuite::FamilleInformee => "Famille informée",
        NatureSuite::CelluleDeVeille => "Transmis à la cellule de veille",
        NatureSuite::SansSuite => "Sans suite",
    }
}

/// Moyenne en millièmes : « 12,5 » ou un tiret.
pub fn moyenne(m: Option<i64>) -> String {
    m.map_or_else(
        || "–".to_string(),
        ent_types::evaluations_v3::formater_milliemes,
    )
}

/// Phrase de seuils d'une position, pour une échelle sur 20 (information : le serveur applique les seuils).
pub fn phrase_seuils(s: &SeuilsAlertes) -> String {
    format!(
        "Baisse de {} point(s) · moyenne basse sous {} · {} matière(s) basses · {} absence(s) ou travail(aux) non rendu(s)",
        moyenne(Some(s.baisse_generale_m)),
        moyenne(Some(s.note_basse_m)),
        s.matieres_sous_seuil,
        s.absences_evaluations
    )
}

/// « Mathématiques : 12,5 puis 10 (−2,5) ».
pub fn phrase_evolution(e: &EvolutionMatiereDto) -> String {
    let base = format!(
        "{} : {} puis {}",
        e.libelle,
        moyenne(e.avant_m),
        moyenne(e.apres_m)
    );
    match e.ecart_m {
        Some(d) if d != 0 => {
            let signe = if d > 0 { "+" } else { "−" };
            format!(
                "{base} ({signe}{})",
                ent_types::evaluations_v3::formater_milliemes(d.abs())
            )
        }
        Some(_) => format!("{base} (stable)"),
        None => base,
    }
}

/// Corps d'une suite : le commentaire est facultatif, borné en caractères ; aucune donnée de santé n'y a sa place.
pub fn corps_suite(
    periode: Uuid,
    nature: &str,
    commentaire: &str,
) -> Result<PoserSuiteBody, String> {
    let nature =
        NatureSuite::parse(nature).ok_or_else(|| "Choisissez la suite donnée.".to_string())?;
    let c = commentaire.trim();
    if c.chars().count() > COMMENTAIRE_MAX {
        return Err(format!(
            "Le commentaire ne peut pas dépasser {COMMENTAIRE_MAX} caractères."
        ));
    }
    Ok(PoserSuiteBody {
        periode_id: periode,
        nature,
        commentaire: (!c.is_empty()).then(|| c.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evolution_en_faits() {
        let e = EvolutionMatiereDto {
            matiere_id: None,
            libelle: "Maths".into(),
            avant_m: Some(12_500),
            apres_m: Some(10_000),
            ecart_m: Some(-2_500),
        };
        assert_eq!(phrase_evolution(&e), "Maths : 12,5 puis 10 (−2,5)");
        let s = EvolutionMatiereDto {
            ecart_m: Some(0),
            ..e.clone()
        };
        assert!(phrase_evolution(&s).ends_with("(stable)"));
        let n = EvolutionMatiereDto {
            ecart_m: None,
            avant_m: None,
            ..e
        };
        assert_eq!(phrase_evolution(&n), "Maths : – puis 10");
    }

    #[test]
    fn suite_commentaire_facultatif_et_borne() {
        let p = Uuid::nil();
        assert!(corps_suite(p, "inconnue", "").is_err());
        let b = corps_suite(p, "entretien_prevu", "  ").unwrap();
        assert_eq!(b.commentaire, None);
        assert_eq!(b.nature, NatureSuite::EntretienPrevu);
        let b = corps_suite(p, "vue", " à suivre ").unwrap();
        assert_eq!(b.commentaire.as_deref(), Some("à suivre"));
        assert!(corps_suite(p, "vue", &"é".repeat(501)).is_err());
        assert!(corps_suite(p, "vue", &"é".repeat(500)).is_ok());
    }

    #[test]
    fn seuils_en_mots() {
        let s = PositionAlertes::Normal.seuils(20_000);
        assert!(phrase_seuils(&s).contains("Baisse de 2 point"));
        assert!(phrase_seuils(&s).contains("sous 8"));
        assert_eq!(
            libelle_position(PositionAlertes::Strict),
            "Strict : plus d'alertes"
        );
    }

    #[test]
    fn toutes_les_suites_ont_un_libelle() {
        for n in NatureSuite::TOUTES {
            assert!(!libelle_suite(n).is_empty());
        }
    }

    /// Les routes des alertes et des absences répétées attendent la période de l'année (§20).
    #[test]
    fn la_periode_choisie_est_celle_de_l_annee() {
        let source = include_str!("mod.rs");
        assert!(source.contains("periodes_notes_annee()"));
        assert!(!source.contains("periodes_notes()"));
    }
}
