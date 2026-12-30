//! Socle 51, lot PBA3 : règles pures du BTS (aucun accès à la base, aucune horloge : la date de référence est un paramètre,
//! règle 33). Sources : C. éduc. D643-15, D643-19 à D643-23, D643-33 et D643-34 (conception `LOTS_POSTBAC_PBA3_CONCEPTION.md` §2).

/// Crédits européens emportés par le diplôme (D643-33).
pub const CREDITS_DIPLOME: i32 = 120;
/// Durée de validité d'une note et d'une unité conservées (D643-15, D643-23), en sessions.
pub const VALIDITE_BENEFICE_SESSIONS: i32 = 5;
/// Seuil de gratification d'un stage : plus de 2 mois dans la même année d'enseignement (308 h, 44 jours de 7 h).
pub const STAGE_GRATIFICATION_JOURS: i32 = 44;
/// Plafond d'un stage chez un même organisme et par année : 6 mois (924 h, 132 jours de 7 h).
pub const STAGE_PLAFOND_JOURS: i32 = 132;
/// Pondération des heures d'enseignement en STS pour les maxima de service (décret 2014-940, art. 7).
pub const PONDERATION_STS_CENTIEMES: i64 = 125;

pub const VOIES: [&str; 5] = [
    "scolaire",
    "apprentissage",
    "formation_continue",
    "distance",
    "individuel",
];
pub const MODES: [&str; 4] = ["ccf", "ponctuel", "benefice", "dispense"];

pub fn voie_valide(v: &str) -> bool {
    VOIES.contains(&v)
}

pub fn mode_valide(m: &str) -> bool {
    MODES.contains(&m)
}

/// Voies pour lesquelles la forme progressive est ouverte sans dérogation (D643-22).
pub fn forme_progressive_libre(voie: &str) -> bool {
    matches!(voie, "formation_continue" | "distance" | "individuel")
}

/// Note conservée par bénéfice : ≥ 10 en forme globale ; toute note en forme progressive (D643-23).
pub fn note_conservable(note_centiemes: i32, forme: &str) -> bool {
    (0..=2000).contains(&note_centiemes) && (note_centiemes >= 1000 || forme == "progressive")
}

/// Dernière session où le bénéfice vaut (5 sessions après l'obtention).
pub fn valable_jusqu_session(session_obtention: i32) -> i32 {
    session_obtention + VALIDITE_BENEFICE_SESSIONS
}

/// Entrées de la déduction du mode d'une épreuve pour un candidat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntreeMode<'a> {
    pub voie: &'a str,
    /// Une habilitation vivante couvre (unité, spécialité, voie) à la date de référence.
    pub habilitation_vivante: bool,
    /// Forme prévue par le règlement particulier pour les voies admises au CCF : `ccf` ou `ponctuel`.
    pub forme_voies_ccf: &'a str,
    /// Bénéfice non renoncé, de la spécialité et de l'épreuve, encore valable à la session du candidat.
    pub benefice_valide_demande: bool,
}

/// Mode proposé pour une épreuve (D643-19). Ne s'applique jamais seul : l'application est un geste humain.
pub fn mode_deduit(e: &EntreeMode<'_>) -> &'static str {
    if e.benefice_valide_demande {
        return "benefice";
    }
    match e.voie {
        "distance" | "individuel" => "ponctuel",
        _ if !e.habilitation_vivante => "ponctuel",
        _ if e.forme_voies_ccf == "ccf" => "ccf",
        _ => "ponctuel",
    }
}

/// Total des crédits des épreuves obligatoires d'un référentiel : `(credits, facultative)`.
pub fn total_obligatoire(epreuves: &[(i32, bool)]) -> i32 {
    epreuves
        .iter()
        .filter(|(_, fac)| !fac)
        .map(|(c, _)| *c)
        .sum()
}

/// Un référentiel se publie quand ses épreuves obligatoires portent exactement 120 crédits et qu'il y a au plus 2 facultatives.
pub fn publication_possible(epreuves: &[(i32, bool)]) -> Result<(), String> {
    let total = total_obligatoire(epreuves);
    if total != CREDITS_DIPLOME {
        return Err(format!(
            "les épreuves obligatoires portent {total} crédits au lieu de {CREDITS_DIPLOME}"
        ));
    }
    if epreuves.iter().filter(|(_, fac)| *fac).count() > 2 {
        return Err("au plus deux épreuves facultatives".to_string());
    }
    Ok(())
}

/// Moins de la moitié des épreuves obligatoires en CCF : avertissement (D643-19), jamais un refus.
pub fn moins_de_la_moitie_en_ccf(obligatoires: usize, en_ccf: usize) -> bool {
    obligatoires > 0 && en_ccf * 2 < obligatoires
}

/// Alerte de durée d'un stage (jours de 7 heures déjà planifiés pour la même année d'enseignement).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlerteStage {
    SousLeMinimum,
    Gratification,
    Plafond,
}

/// `jours_annee` : total des jours de stage de l'étudiant sur l'année d'enseignement ; `jours_organisme` : le plus long total chez un
/// même organisme ; `jours_min` : exigence du référentiel pour sa voie et son année (0 si aucune).
pub fn alertes_stage(jours_annee: i32, jours_organisme: i32, jours_min: i32) -> Vec<AlerteStage> {
    let mut a = Vec::new();
    if jours_annee < jours_min {
        a.push(AlerteStage::SousLeMinimum);
    }
    if jours_annee > STAGE_GRATIFICATION_JOURS {
        a.push(AlerteStage::Gratification);
    }
    if jours_organisme > STAGE_PLAFOND_JOURS {
        a.push(AlerteStage::Plafond);
    }
    a
}

/// Heures hebdomadaires (en dixièmes d'heure) pondérées par 1,25, en dixièmes d'heure arrondis au plus proche (jamais de flottant).
pub fn heures_ponderees_dixiemes(dixiemes: i64) -> i64 {
    (dixiemes * PONDERATION_STS_CENTIEMES + 50) / 100
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e<'a>(voie: &'a str, hab: bool, forme: &'a str, benef: bool) -> EntreeMode<'a> {
        EntreeMode {
            voie,
            habilitation_vivante: hab,
            forme_voies_ccf: forme,
            benefice_valide_demande: benef,
        }
    }

    #[test]
    fn table_de_verite_du_mode() {
        assert_eq!(mode_deduit(&e("scolaire", true, "ccf", false)), "ccf");
        assert_eq!(
            mode_deduit(&e("scolaire", true, "ponctuel", false)),
            "ponctuel"
        );
        // Apprenti d'une UFA privée sans arrêté du recteur : ponctuel (CPB-32).
        assert_eq!(
            mode_deduit(&e("apprentissage", false, "ccf", false)),
            "ponctuel"
        );
        assert_eq!(mode_deduit(&e("apprentissage", true, "ccf", false)), "ccf");
        assert_eq!(mode_deduit(&e("distance", true, "ccf", false)), "ponctuel");
        assert_eq!(
            mode_deduit(&e("individuel", true, "ccf", false)),
            "ponctuel"
        );
        // Le bénéfice, quand il est demandé et valable, l'emporte ; sans demande il ne s'applique pas d'office.
        assert_eq!(mode_deduit(&e("scolaire", true, "ccf", true)), "benefice");
        assert_eq!(mode_deduit(&e("scolaire", true, "ccf", false)), "ccf");
    }

    #[test]
    fn un_referentiel_se_publie_a_120_credits_obligatoires() {
        let ok = vec![(60, false), (60, false), (0, true), (0, true)];
        assert!(publication_possible(&ok).is_ok());
        assert!(publication_possible(&[(59, false), (60, false)]).is_err());
        assert!(publication_possible(&[(61, false), (60, false)]).is_err());
        let trois = vec![(120, false), (0, true), (0, true), (0, true)];
        assert!(publication_possible(&trois).is_err());
        assert_eq!(total_obligatoire(&[(10, false), (5, true)]), 10);
    }

    #[test]
    fn moitie_en_ccf() {
        assert!(moins_de_la_moitie_en_ccf(6, 2));
        assert!(!moins_de_la_moitie_en_ccf(6, 3));
        assert!(!moins_de_la_moitie_en_ccf(0, 0));
    }

    #[test]
    fn benefice_de_notes() {
        assert!(note_conservable(1000, "globale"));
        assert!(!note_conservable(999, "globale"));
        assert!(note_conservable(500, "progressive"));
        assert!(!note_conservable(2001, "progressive"));
        assert_eq!(valable_jusqu_session(2026), 2031);
        assert!(forme_progressive_libre("distance"));
        assert!(!forme_progressive_libre("scolaire"));
    }

    #[test]
    fn alertes_de_stage() {
        // 9 semaines de 5 jours = 45 jours : gratification ; 27 semaines chez un organisme : plafond.
        assert_eq!(alertes_stage(45, 45, 0), vec![AlerteStage::Gratification]);
        assert_eq!(
            alertes_stage(150, 140, 0),
            vec![AlerteStage::Gratification, AlerteStage::Plafond]
        );
        assert_eq!(alertes_stage(20, 20, 30), vec![AlerteStage::SousLeMinimum]);
        assert!(alertes_stage(44, 44, 30).is_empty());
    }

    #[test]
    fn ponderation_sans_flottant() {
        assert_eq!(heures_ponderees_dixiemes(100), 125); // 10 h → 12,5 h
        assert_eq!(heures_ponderees_dixiemes(15), 19); // 1,5 h → 1,875 h arrondi à 1,9 h
        assert_eq!(heures_ponderees_dixiemes(0), 0);
    }
}
