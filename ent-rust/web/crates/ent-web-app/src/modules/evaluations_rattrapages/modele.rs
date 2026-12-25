//! Logique d'écran pure des rattrapages et des dispenses (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : les droits (professeur du cours, vie scolaire, direction), les échéances, les motifs
//! exigés après l'échéance, l'attribution du zéro (jamais pour une absence : seulement après l'absence non justifiée à
//! l'évaluation de remplacement) et l'absence de tout motif de santé sont décidés par le serveur. L'écran dit les états
//! en mots simples, prépare les corps et refuse seulement ce que le serveur refuserait de toute façon.

use chrono::{NaiveDate, NaiveTime};
use ent_types::evaluations_v4::{
    AnnulerRattrapageBody, AttribuerZeroBody, DeclarerDispenseBody, DeplacerRattrapageBody,
    NoterRattrapageBody, PlanifierRattrapageBody, PropositionAppliqueeDto, PropositionDto,
    ReconvoquerBody, SEUIL_ABSENCES_REPETEES,
};
use uuid::Uuid;

/// Bornes du motif écrit (3 à 500 caractères) : celles du serveur.
pub const MOTIF_MIN: usize = 3;
pub const MOTIF_MAX: usize = 500;

/// Modalités proposées (le catalogue fermé du serveur).
pub const MODALITES: [(&str, &str); 4] = [
    ("", "Non précisée"),
    ("ecrit", "Écrit"),
    ("oral", "Oral"),
    ("numerique", "Numérique"),
];

/// Natures de dispense (le catalogue fermé du serveur) ; jamais de motif.
pub const NATURES: [(&str, &str); 3] = [
    ("dispense", "Dispense"),
    ("inaptitude_totale", "Inaptitude totale"),
    ("inaptitude_partielle", "Inaptitude partielle"),
];

pub fn libelle_modalite(code: &str) -> String {
    match code {
        "ecrit" => "Écrit",
        "oral" => "Oral",
        "numerique" => "Numérique",
        "autre" => "Autre",
        "" => "Non précisée",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_nature_dispense(code: &str) -> String {
    NATURES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

pub fn libelle_nature(code: &str) -> String {
    match code {
        "rattrapage" => "Rattrapage",
        "remplacement" => "Évaluation de remplacement",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_etat(code: &str) -> String {
    match code {
        "convoque" => "Convoqué",
        "passe" => "Passé",
        "absent_justifie" => "Absent, justifié",
        "absent_non_justifie" => "Absent, non justifié",
        "annule" => "Annulé",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Ton d'un état : `ok`, `info`, `avertissement` ou `neutre`.
pub fn ton_etat(code: &str, echu: bool) -> &'static str {
    match code {
        "passe" => "ok",
        "convoque" if echu => "avertissement",
        "convoque" => "info",
        "absent_non_justifie" => "avertissement",
        _ => "neutre",
    }
}

/// Seule une convocation en cours se note, se déplace ou s'annule (le serveur refuse sinon).
pub fn est_en_cours(etat: &str) -> bool {
    etat == "convoque"
}

/// Convoquer de nouveau n'a de sens qu'après une convocation terminée sans note.
pub fn peut_reconvoquer(etat: &str) -> bool {
    matches!(etat, "annule" | "absent_justifie" | "absent_non_justifie")
}

/// Phrase de planning : « le 12 janvier à 10:30 · salle 12 · écrit ».
pub fn phrase_planning(
    date: &str,
    heure: Option<NaiveTime>,
    lieu: Option<&str>,
    modalite: &str,
) -> String {
    let mut s = format!("Le {date}");
    if let Some(h) = heure {
        s.push_str(&format!(" à {}", h.format("%H:%M")));
    }
    if let Some(l) = lieu.map(str::trim).filter(|l| !l.is_empty()) {
        s.push_str(&format!(" · {l}"));
    }
    s.push_str(&format!(" · {}", libelle_modalite(modalite)));
    s
}

pub fn phrase_echeance(date: &str, echu: bool) -> String {
    if echu {
        format!("Échéance dépassée depuis le {date}")
    } else {
        format!("À passer avant le {date}")
    }
}

fn texte(valeur: &str) -> Option<String> {
    let v = valeur.trim();
    (!v.is_empty()).then(|| v.to_string())
}

fn date(valeur: &str, nom: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(valeur.trim(), "%Y-%m-%d")
        .map_err(|_| format!("{nom} : date invalide."))
}

fn date_option(valeur: &str, nom: &str) -> Result<Option<NaiveDate>, String> {
    if valeur.trim().is_empty() {
        Ok(None)
    } else {
        date(valeur, nom).map(Some)
    }
}

fn heure(valeur: &str) -> Result<Option<NaiveTime>, String> {
    let v = valeur.trim();
    if v.is_empty() {
        return Ok(None);
    }
    NaiveTime::parse_from_str(v, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(v, "%H:%M:%S"))
        .map(Some)
        .map_err(|_| "Heure invalide.".to_string())
}

/// Motif écrit : 3 à 500 caractères (compte de caractères, pas d'octets).
pub fn motif_valide(motif: &str) -> Result<String, String> {
    let m = motif.trim();
    let n = m.chars().count();
    if (MOTIF_MIN..=MOTIF_MAX).contains(&n) {
        Ok(m.to_string())
    } else {
        Err(format!(
            "Le motif doit faire entre {MOTIF_MIN} et {MOTIF_MAX} caractères."
        ))
    }
}

fn motif_facultatif(motif: &str) -> Result<Option<String>, String> {
    if motif.trim().is_empty() {
        Ok(None)
    } else {
        motif_valide(motif).map(Some)
    }
}

/// Champs d'une convocation, tels que saisis.
#[derive(Debug, Clone, Default)]
pub struct ChampsConvocation {
    pub prevu_le: String,
    pub heure: String,
    pub lieu: String,
    pub modalite: String,
    pub echeance: String,
    pub motif: String,
}

pub fn corps_planifier(
    evaluation: Uuid,
    eleves: &[Uuid],
    c: &ChampsConvocation,
) -> Result<PlanifierRattrapageBody, String> {
    if eleves.is_empty() {
        return Err("Ajoutez au moins un élève.".to_string());
    }
    Ok(PlanifierRattrapageBody {
        evaluation_id: evaluation,
        eleves: eleves.to_vec(),
        prevu_le: date(&c.prevu_le, "Jour prévu")?,
        heure: heure(&c.heure)?,
        lieu: texte(&c.lieu),
        modalite: texte(&c.modalite),
        echeance: date_option(&c.echeance, "Échéance")?,
        motif: motif_facultatif(&c.motif)?,
    })
}

pub fn corps_deplacer(
    version: i32,
    c: &ChampsConvocation,
) -> Result<DeplacerRattrapageBody, String> {
    Ok(DeplacerRattrapageBody {
        prevu_le: date(&c.prevu_le, "Jour prévu")?,
        heure: heure(&c.heure)?,
        lieu: texte(&c.lieu),
        modalite: texte(&c.modalite),
        echeance: date_option(&c.echeance, "Échéance")?,
        version_attendue: version,
        motif: motif_facultatif(&c.motif)?,
    })
}

pub fn corps_reconvoquer(c: &ChampsConvocation) -> Result<ReconvoquerBody, String> {
    Ok(ReconvoquerBody {
        prevu_le: date(&c.prevu_le, "Jour prévu")?,
        heure: heure(&c.heure)?,
        lieu: texte(&c.lieu),
        modalite: texte(&c.modalite),
        echeance: date_option(&c.echeance, "Échéance")?,
    })
}

/// Résultat d'un rattrapage : `absence` vide pour une note, `justifiee` ou `non_justifiee` sinon.
pub fn corps_noter(
    version: i32,
    texte_note: &str,
    absence: &str,
    motif: &str,
) -> Result<NoterRattrapageBody, String> {
    let absence = texte(absence);
    let note = texte(texte_note);
    if absence.is_none() && note.is_none() {
        return Err("Saisissez une note ou indiquez une absence.".to_string());
    }
    Ok(NoterRattrapageBody {
        texte: if absence.is_some() { None } else { note },
        absence,
        version_attendue: version,
        motif: motif_facultatif(motif)?,
    })
}

pub fn corps_annuler(version: i32, motif: &str) -> Result<AnnulerRattrapageBody, String> {
    Ok(AnnulerRattrapageBody {
        motif: motif_valide(motif)?,
        version_attendue: version,
    })
}

/// Le zéro exige la confirmation explicite de la lecture de la référence.
pub fn corps_zero(version: i32, confirme: bool, motif: &str) -> Result<AttribuerZeroBody, String> {
    if !confirme {
        return Err("Confirmez avoir lu la référence réglementaire.".to_string());
    }
    Ok(AttribuerZeroBody {
        confirme,
        version_attendue: version,
        motif: motif_facultatif(motif)?,
    })
}

pub fn corps_dispense(
    eleve: Uuid,
    matiere: &str,
    nature: &str,
    du: &str,
    au: &str,
) -> Result<DeclarerDispenseBody, String> {
    let du = date(du, "Début")?;
    let au = date_option(au, "Fin")?;
    if au.is_some_and(|a| a < du) {
        return Err("La fin ne peut pas précéder le début.".to_string());
    }
    Ok(DeclarerDispenseBody {
        eleve_id: eleve,
        matiere_id: Uuid::parse_str(matiere.trim()).ok(),
        nature: nature.to_string(),
        du,
        au,
    })
}

/// Phrase d'une proposition de statut (jamais de motif).
pub fn phrase_proposition(p: &PropositionDto) -> String {
    match p.statut.as_str() {
        "absent" => match p.justification.as_deref() {
            Some("justifiee") => "Absent, absence justifiée".to_string(),
            Some("non_justifiee") => "Absent, absence non justifiée".to_string(),
            _ => "Absent, justification en attente".to_string(),
        },
        "dispense" => match p.nature_dispense.as_deref() {
            Some(n) => libelle_nature_dispense(n),
            None => "Dispensé".to_string(),
        },
        autre => autre.to_string(),
    }
}

pub fn libelle_issue(a: &PropositionAppliqueeDto) -> String {
    match a.issue.as_str() {
        "ecrit" => "Statut écrit",
        "deja_saisi" => "Déjà saisi, laissé tel quel",
        "non_propose" => "Rien à proposer",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Phrase de l'alerte d'absences répétées (un fait, un nombre).
pub fn phrase_absences_repetees(nb: u32, remplacement_convoque: bool) -> String {
    let base = format!("{nb} évaluation(s) manquée(s) sans justification dans la période");
    let seuil = usize::try_from(nb).is_ok_and(|n| n >= SEUIL_ABSENCES_REPETEES);
    match (seuil, remplacement_convoque) {
        (_, true) => format!("{base} · une évaluation de remplacement est déjà convoquée"),
        (true, false) => format!("{base} · seuil d'alerte atteint"),
        _ => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn champs() -> ChampsConvocation {
        ChampsConvocation {
            prevu_le: "2026-12-14".into(),
            heure: "10:30".into(),
            lieu: " Salle 12 ".into(),
            modalite: "ecrit".into(),
            echeance: String::new(),
            motif: String::new(),
        }
    }

    #[test]
    fn etats_en_mots() {
        assert_eq!(libelle_etat("absent_non_justifie"), "Absent, non justifié");
        assert_eq!(libelle_etat("inconnu"), "inconnu");
        assert_eq!(ton_etat("convoque", true), "avertissement");
        assert_eq!(ton_etat("convoque", false), "info");
        assert_eq!(ton_etat("passe", false), "ok");
    }

    #[test]
    fn gestes_selon_l_etat() {
        assert!(est_en_cours("convoque"));
        assert!(!est_en_cours("passe"));
        assert!(peut_reconvoquer("annule"));
        assert!(peut_reconvoquer("absent_non_justifie"));
        assert!(!peut_reconvoquer("convoque"));
    }

    #[test]
    fn planifier_exige_un_eleve_et_une_date() {
        let ev = Uuid::nil();
        assert!(corps_planifier(ev, &[], &champs()).is_err());
        let mut c = champs();
        c.prevu_le = "demain".into();
        assert!(corps_planifier(ev, &[Uuid::nil()], &c).is_err());
        let b = corps_planifier(ev, &[Uuid::nil()], &champs()).unwrap();
        assert_eq!(b.lieu.as_deref(), Some("Salle 12"));
        assert_eq!(b.heure, NaiveTime::from_hms_opt(10, 30, 0));
        assert_eq!(b.echeance, None);
        assert_eq!(b.motif, None);
    }

    #[test]
    fn heure_invalide_refusee() {
        let mut c = champs();
        c.heure = "25h".into();
        assert!(corps_reconvoquer(&c).is_err());
        c.heure = String::new();
        assert_eq!(corps_reconvoquer(&c).unwrap().heure, None);
    }

    #[test]
    fn motif_borne_en_caracteres() {
        assert!(motif_valide("ab").is_err());
        assert!(motif_valide("  abc ").is_ok());
        assert!(motif_valide(&"é".repeat(500)).is_ok());
        assert!(motif_valide(&"é".repeat(501)).is_err());
        let mut c = champs();
        c.motif = "ok".into();
        assert!(corps_deplacer(1, &c).is_err());
    }

    #[test]
    fn noter_note_ou_absence() {
        assert!(corps_noter(1, "", "", "").is_err());
        let n = corps_noter(2, " 14,5 ", "", "").unwrap();
        assert_eq!(n.texte.as_deref(), Some("14,5"));
        assert_eq!(n.absence, None);
        // une absence l'emporte : la note saisie est ignorée.
        let a = corps_noter(2, "12", "non_justifiee", "").unwrap();
        assert_eq!(a.texte, None);
        assert_eq!(a.absence.as_deref(), Some("non_justifiee"));
    }

    #[test]
    fn annuler_exige_un_motif() {
        assert!(corps_annuler(1, "  ").is_err());
        assert_eq!(
            corps_annuler(3, "Élève malade").unwrap().version_attendue,
            3
        );
    }

    #[test]
    fn zero_exige_la_confirmation() {
        assert!(corps_zero(1, false, "").is_err());
        let z = corps_zero(1, true, "Absence non justifiée au remplacement").unwrap();
        assert!(z.confirme);
        assert!(corps_zero(1, true, "ab").is_err());
    }

    #[test]
    fn dispense_sans_motif_et_dates_coherentes() {
        let e = Uuid::nil();
        assert!(corps_dispense(e, "", "dispense", "2026-12-10", "2026-12-01").is_err());
        let b = corps_dispense(e, "", "dispense", "2026-12-10", "").unwrap();
        assert_eq!(b.matiere_id, None);
        assert_eq!(b.au, None);
        let m = Uuid::from_u128(7);
        let b = corps_dispense(
            e,
            &m.to_string(),
            "inaptitude_totale",
            "2026-12-10",
            "2026-12-20",
        )
        .unwrap();
        assert_eq!(b.matiere_id, Some(m));
    }

    #[test]
    fn propositions_en_mots() {
        let p = PropositionDto {
            eleve_id: Uuid::nil(),
            statut: "absent".into(),
            justification: Some("non_justifiee".into()),
            source: "appel".into(),
            nature_dispense: None,
            rattrapage_propose: false,
        };
        assert_eq!(phrase_proposition(&p), "Absent, absence non justifiée");
        let d = PropositionDto {
            statut: "dispense".into(),
            nature_dispense: Some("inaptitude_totale".into()),
            justification: None,
            ..p
        };
        assert_eq!(phrase_proposition(&d), "Inaptitude totale");
    }

    #[test]
    fn absences_repetees_en_faits() {
        assert!(phrase_absences_repetees(3, false).contains("seuil"));
        assert!(!phrase_absences_repetees(2, false).contains("seuil"));
        assert!(phrase_absences_repetees(4, true).contains("remplacement"));
    }

    #[test]
    fn planning_lisible() {
        let h = NaiveTime::from_hms_opt(8, 5, 0);
        assert_eq!(
            phrase_planning("14 décembre", h, Some("B2"), "oral"),
            "Le 14 décembre à 08:05 · B2 · Oral"
        );
        assert_eq!(
            phrase_planning("14 décembre", None, None, ""),
            "Le 14 décembre · Non précisée"
        );
    }

    /// Les routes des alertes et des absences répétées attendent la période de l'année (§20).
    #[test]
    fn la_periode_choisie_est_celle_de_l_annee() {
        let source = include_str!("mod.rs");
        assert!(source.contains("periodes_notes_annee()"));
        assert!(!source.contains("periodes_notes()"));
    }
}
