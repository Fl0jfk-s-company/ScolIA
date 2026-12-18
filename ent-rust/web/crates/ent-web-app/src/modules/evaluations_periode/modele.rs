//! Logique d'écran pure de la fin de période (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : les droits (direction), les états de la période et de la classe, les publications faites
//! par l'arrêt (R-V9), les bornes d'une réouverture et le contrôle de 3ᵉ sont décidés par le serveur. L'écran dit les
//! états en mots simples, prépare les corps et refuse seulement ce que le serveur refuserait de toute façon. **Les
//! relances sont des faits** (des nombres) : jamais un nom d'élève.

use chrono::{Duration, NaiveDate};
use ent_types::evaluations_v8::{
    DeciderCorrectionBody, DemandeCorrectionDto, ManquesProfesseurDto, RelancerBody, RouvrirBody,
    MOTIF_REOUVERTURE_MIN, REOUVERTURE_MAX_JOURS,
};
use uuid::Uuid;

pub fn libelle_etat_classe(code: &str) -> String {
    match code {
        "ouverte" => "Notes ouvertes",
        "notes_arretees" => "Notes arrêtées, appréciations ouvertes",
        "appreciations_closes" => "Appréciations closes",
        "conseil_tenu" => "Conseil tenu",
        "close" => "Période close",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Ton d'un état : `ok`, `info`, `avertissement` ou `neutre`.
pub fn ton_etat_classe(code: &str) -> &'static str {
    match code {
        "ouverte" => "avertissement",
        "notes_arretees" => "info",
        "appreciations_closes" | "conseil_tenu" | "close" => "ok",
        _ => "neutre",
    }
}

/// Le geste d'arrêt des notes n'a de sens que sur une classe encore ouverte (le serveur refuse sinon).
pub fn peut_arreter(etat: &str) -> bool {
    etat == "ouverte"
}

/// La clôture des appréciations n'a de sens qu'une fois les notes arrêtées.
pub fn peut_clore_appreciations(etat: &str) -> bool {
    etat == "notes_arretees"
}

/// Phrase sur les jours restants avant l'arrêt (négatif : passé).
pub fn phrase_jours_avant_arret(jours: Option<i64>) -> String {
    match jours {
        None => "Aucune date d'arrêt fixée".to_string(),
        Some(0) => "L'arrêt des notes est aujourd'hui".to_string(),
        Some(1) => "L'arrêt des notes est demain".to_string(),
        Some(j) if j > 1 => format!("L'arrêt des notes est dans {j} jours"),
        Some(-1) => "La date d'arrêt est passée depuis 1 jour".to_string(),
        Some(j) => format!("La date d'arrêt est passée depuis {} jours", -j),
    }
}

/// Phrase sur ce qui manque à un professeur (des nombres, jamais un élève).
pub fn phrase_manques(m: &ManquesProfesseurDto) -> String {
    let mut v = Vec::new();
    if m.non_publiees > 0 {
        v.push(format!("{} évaluation(s) non publiée(s)", m.non_publiees));
    }
    if m.cases_vides > 0 {
        v.push(format!("{} case(s) vide(s)", m.cases_vides));
    }
    if m.cours_sans_evaluation > 0 {
        v.push(format!("{} cours sans évaluation", m.cours_sans_evaluation));
    }
    if m.appreciations_manquantes > 0 {
        v.push(format!(
            "{} appréciation(s) manquante(s)",
            m.appreciations_manquantes
        ));
    }
    if v.is_empty() {
        "Rien ne manque".to_string()
    } else {
        v.join(" · ")
    }
}

/// Relance : tous les professeurs à qui il manque quelque chose (liste vide, comme le serveur), message prérempli.
pub fn corps_relance(professeurs: Vec<Uuid>) -> RelancerBody {
    RelancerBody {
        professeurs,
        message: None,
    }
}

fn date(brut: &str) -> Result<NaiveDate, &'static str> {
    NaiveDate::parse_from_str(brut.trim(), "%Y-%m-%d").map_err(|_| "Date invalide.")
}

pub fn date_arret(brut: &str) -> Result<NaiveDate, &'static str> {
    if brut.trim().is_empty() {
        return Err("Indiquez la date d'arrêt.");
    }
    date(brut)
}

/// Réouverture : motif écrit (au moins 10 caractères), durée bornée à un mois, état visé ; le serveur juge le reste.
pub fn corps_reouverture(
    classe: Uuid,
    motif: &str,
    jusqu_au: &str,
    vers: &str,
    aujourdhui: NaiveDate,
) -> Result<RouvrirBody, String> {
    let m = motif.trim();
    if m.chars().count() < MOTIF_REOUVERTURE_MIN {
        return Err(format!(
            "Le motif doit faire au moins {MOTIF_REOUVERTURE_MIN} caractères."
        ));
    }
    if jusqu_au.trim().is_empty() {
        return Err("Indiquez le dernier jour de la réouverture.".to_string());
    }
    let fin = date(jusqu_au).map_err(str::to_string)?;
    if fin < aujourdhui {
        return Err("Le dernier jour ne peut pas être passé.".to_string());
    }
    if fin > aujourdhui + Duration::days(REOUVERTURE_MAX_JOURS) {
        return Err(format!(
            "Une réouverture dure {REOUVERTURE_MAX_JOURS} jours au plus."
        ));
    }
    Ok(RouvrirBody {
        classes: vec![classe],
        motif: m.to_string(),
        jusqu_au: fin,
        vers: (!vers.is_empty()).then(|| vers.to_string()),
    })
}

pub const VERS_REOUVERTURE: &[(&str, &str)] = &[
    ("ouverte", "Notes ouvertes (saisie des notes)"),
    ("notes_arretees", "Appréciations seulement"),
];

// ─── V8b : corrections après l'arrêt, instantanés ───

pub fn libelle_etat_demande(code: &str) -> &'static str {
    match code {
        "en_attente" => "En attente de décision",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "retiree" => "Retirée",
        _ => "État inconnu",
    }
}

pub fn libelle_statut_resultat(code: &str) -> &'static str {
    match code {
        "note" => "Note",
        "absent" => "Absent",
        "a_rattraper" => "À rattraper",
        "dispense" => "Dispensé",
        "non_rendu" => "Non rendu",
        "non_note" => "Non noté",
        _ => "Autre statut",
    }
}

/// Millièmes de point → « 12,5 » (dixième, virgule française).
pub fn points(m: i64) -> String {
    let dixiemes = (m.abs() + 50) / 100;
    let t = format!("{},{}", dixiemes / 10, dixiemes % 10);
    if m < 0 && dixiemes != 0 {
        format!("−{t}")
    } else {
        t
    }
}

fn avant_apres(avant: Option<i64>, apres: Option<i64>) -> String {
    let f = |m: Option<i64>| m.map_or_else(|| "—".to_string(), points);
    format!("{} → {}", f(avant), f(apres))
}

/// Effet d'une demande sur les moyennes, en mots (jamais un classement).
pub fn phrase_effet_demande(d: &DemandeCorrectionDto) -> String {
    format!(
        "Moyenne de la matière : {} · moyenne générale : {}",
        avant_apres(d.matiere_avant_m, d.matiere_apres_m),
        avant_apres(d.generale_avant_m, d.generale_apres_m)
    )
}

pub fn phrase_effet(
    matiere: (Option<i64>, Option<i64>),
    generale: (Option<i64>, Option<i64>),
) -> String {
    format!(
        "Moyenne de la matière : {} · moyenne générale : {}",
        avant_apres(matiere.0, matiere.1),
        avant_apres(generale.0, generale.1)
    )
}

/// Phrase du changement d'une case dans le journal des corrections.
pub fn phrase_changement(
    statut_avant: Option<&str>,
    valeur_avant: Option<i64>,
    statut_apres: &str,
    valeur_apres: Option<i64>,
) -> String {
    let case = |s: Option<&str>, v: Option<i64>| match (s, v) {
        (None, _) => "vide".to_string(),
        (Some("note"), Some(v)) => points(v),
        (Some(s), _) => libelle_statut_resultat(s).to_string(),
    };
    format!(
        "{} → {}",
        case(statut_avant, valeur_avant),
        case(Some(statut_apres), valeur_apres)
    )
}

/// Décision : un refus est motivé (le serveur l'exige) ; une acceptation peut garder un motif pour le journal.
pub fn corps_decision_correction(
    accepter: bool,
    motif: &str,
) -> Result<DeciderCorrectionBody, &'static str> {
    let m = motif.trim();
    if !accepter && m.is_empty() {
        return Err("Un refus est motivé.");
    }
    Ok(DeciderCorrectionBody {
        accepter,
        motif: (!m.is_empty()).then(|| m.to_string()),
    })
}

/// Reprise de l'instantané : motif écrit (la nouvelle version le garde).
pub fn motif_reprise(brut: &str) -> Result<String, &'static str> {
    let m = brut.trim();
    if m.is_empty() {
        return Err("Indiquez pourquoi vous reprenez l'instantané.");
    }
    Ok(m.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn gestes_selon_etat() {
        assert!(peut_arreter("ouverte"));
        assert!(!peut_arreter("notes_arretees"));
        assert!(peut_clore_appreciations("notes_arretees"));
        assert!(!peut_clore_appreciations("ouverte"));
        assert_eq!(libelle_etat_classe("inconnu"), "inconnu");
    }

    #[test]
    fn jours_avant_arret_en_mots() {
        assert_eq!(phrase_jours_avant_arret(None), "Aucune date d'arrêt fixée");
        assert!(phrase_jours_avant_arret(Some(0)).contains("aujourd'hui"));
        assert!(phrase_jours_avant_arret(Some(1)).contains("demain"));
        assert!(phrase_jours_avant_arret(Some(5)).contains("5 jours"));
        assert!(phrase_jours_avant_arret(Some(-3)).contains("depuis 3 jours"));
    }

    #[test]
    fn manques_en_nombres() {
        let m = ManquesProfesseurDto {
            prof_user_id: Uuid::nil(),
            non_publiees: 2,
            cases_vides: 0,
            cours_sans_evaluation: 1,
            appreciations_manquantes: 0,
            message: String::new(),
            relance_aujourdhui: false,
        };
        assert_eq!(
            phrase_manques(&m),
            "2 évaluation(s) non publiée(s) · 1 cours sans évaluation"
        );
        let rien = ManquesProfesseurDto {
            non_publiees: 0,
            cours_sans_evaluation: 0,
            ..m
        };
        assert_eq!(phrase_manques(&rien), "Rien ne manque");
    }

    #[test]
    fn reouverture_motivee_et_bornee() {
        let c = Uuid::nil();
        let auj = d(2026, 12, 5);
        assert!(corps_reouverture(c, "court", "2026-12-10", "", auj).is_err());
        assert!(corps_reouverture(c, "Erreur de saisie à corriger", "", "", auj).is_err());
        assert!(
            corps_reouverture(c, "Erreur de saisie à corriger", "2026-12-01", "", auj).is_err()
        );
        assert!(
            corps_reouverture(c, "Erreur de saisie à corriger", "2027-03-01", "", auj).is_err()
        );
        let b = corps_reouverture(
            c,
            " Erreur de saisie à corriger ",
            "2026-12-10",
            "ouverte",
            auj,
        )
        .unwrap();
        assert_eq!(b.classes, vec![c]);
        assert_eq!(b.vers.as_deref(), Some("ouverte"));
        assert!(date_arret("").is_err());
        assert!(date_arret("2026-12-20").is_ok());
        assert!(corps_relance(vec![]).professeurs.is_empty());
    }

    #[test]
    fn corrections_et_instantanes() {
        assert!(corps_decision_correction(false, " ").is_err());
        assert!(corps_decision_correction(true, "").unwrap().motif.is_none());
        assert_eq!(
            corps_decision_correction(false, " erreur ")
                .unwrap()
                .motif
                .as_deref(),
            Some("erreur")
        );
        assert_eq!(points(12_500), "12,5");
        assert_eq!(
            phrase_changement(None, None, "note", Some(14_000)),
            "vide → 14,0"
        );
        assert_eq!(
            phrase_changement(Some("note"), Some(9_000), "absent", None),
            "9,0 → Absent"
        );
        assert!(
            phrase_effet((Some(11_000), Some(12_000)), (None, Some(10_000))).contains("— → 10,0")
        );
        assert!(motif_reprise("  ").is_err());
        assert_eq!(libelle_etat_demande("acceptee"), "Acceptée");
    }
}
