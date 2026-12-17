//! Logique pure des écrans « fraude », « oraux » et « CCF » (socle 38, EX9 à EX11) : libellés, contrôles avant envoi,
//! étape proposée. Sans Leptos ni réseau ; le serveur reste l'autorité (droits, états, verrou, habilitation).
//! Aucune sanction n'est proposée par l'écran (R-EX24) et aucune note n'est suggérée (R-EX27).

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use ent_web_api::{
    CritereDto, CritereGrilleDto, DemandePlanningDto, FraudeDto, NouveauPassageOralDto,
    NouvelleFraudeDto, NouvelleNoteOralDto, NouvelleSituationDto, SituationDto,
};
use ent_web_ui::TonEtat;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::noyau::temps::paris_vers_utc;

// ── EX9 : fraude présumée ──────────────────────────────────────────────────────────────────────

pub fn libelle_etat_fraude(e: &str) -> &'static str {
    match e {
        "constate" => "Constaté",
        "rapporte" => "Rapport remis",
        "clos" => "Clos",
        _ => "État inconnu",
    }
}

pub fn ton_etat_fraude(e: &str) -> TonEtat {
    match e {
        "constate" => TonEtat::Avertissement,
        "rapporte" => TonEtat::Info,
        "clos" => TonEtat::Neutre,
        _ => TonEtat::Neutre,
    }
}

/// Suites possibles, décidées par la direction seule, avec motif. Aucune ne s'intitule « sanction » (R-EX24) :
/// une procédure disciplinaire est un geste humain du socle 13.
pub fn options_decision() -> Vec<(String, String)> {
    [
        ("maintien", "Maintien de l'épreuve"),
        ("annulation_epreuve", "Annulation de l'épreuve pour l'élève"),
        (
            "procedure_disciplinaire",
            "Ouverture d'une procédure disciplinaire",
        ),
        ("sans_suite", "Sans suite"),
    ]
    .iter()
    .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
    .collect()
}

pub fn libelle_decision(d: &str) -> &'static str {
    match d {
        "maintien" => "Maintien de l'épreuve",
        "annulation_epreuve" => "Épreuve annulée pour l'élève",
        "procedure_disciplinaire" => "Procédure disciplinaire à ouvrir",
        "sans_suite" => "Sans suite",
        _ => "Décision inconnue",
    }
}

/// Ce que l'on propose ensuite sur un dossier. Le serveur vérifie tout encore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionsFraude {
    pub rapport: bool,
    pub signature: bool,
    pub transmission: bool,
    pub decision: bool,
}

pub fn actions_fraude(f: &FraudeDto) -> ActionsFraude {
    ActionsFraude {
        rapport: f.etat == "constate",
        signature: f.etat == "rapporte",
        transmission: f.etat != "constate" && f.transmission_declaree_le.is_none(),
        decision: f.etat == "rapporte",
    }
}

pub fn valider_declaration(
    salle: &str,
    candidat: &str,
    constat: &str,
    pieces: &str,
    temoin: &str,
) -> Result<NouvelleFraudeDto, String> {
    let salle_epreuve_id = salle
        .parse::<Uuid>()
        .map_err(|_| "Choisissez la salle.".to_string())?;
    let candidat_id = candidat
        .parse::<Uuid>()
        .map_err(|_| "Choisissez le candidat.".to_string())?;
    let constat = constat.trim();
    if constat.chars().count() < 10 || constat.chars().count() > 1500 {
        return Err(
            "Décrivez les faits constatés (10 à 1500 caractères), sans qualifier la fraude.".into(),
        );
    }
    let pieces = pieces.trim();
    if pieces.chars().count() > 400 {
        return Err("Les pièces saisies : 400 caractères au plus.".into());
    }
    let temoins = match temoin.trim() {
        "" => vec![],
        t => vec![t
            .parse::<Uuid>()
            .map_err(|_| "Témoin invalide.".to_string())?],
    };
    Ok(NouvelleFraudeDto {
        salle_epreuve_id,
        candidat_id,
        constat: constat.to_string(),
        pieces_saisies: (!pieces.is_empty()).then(|| pieces.to_string()),
        temoins,
    })
}

/// SHA-256 hexadécimal (64 caractères) du texte du rapport : le serveur n'en garde que la référence et l'empreinte.
pub fn empreinte_rapport(texte: &str) -> String {
    let mut h = Sha256::new();
    h.update(texte.trim().as_bytes());
    h.finalize().iter().map(|o| format!("{o:02x}")).collect()
}

pub fn valider_rapport(reference: &str, texte: &str) -> Result<(String, String), String> {
    let reference = reference.trim();
    if reference.is_empty() || reference.chars().count() > 300 {
        return Err("La référence du rapport est obligatoire (300 caractères au plus).".into());
    }
    if texte.trim().chars().count() < 20 {
        return Err(
            "Rédigez le rapport (20 caractères au moins) : seule son empreinte est conservée."
                .into(),
        );
    }
    Ok((reference.to_string(), empreinte_rapport(texte)))
}

pub fn valider_decision(decision: &str, motif: &str) -> Result<(String, String), String> {
    if !options_decision().iter().any(|(c, _)| c == decision) {
        return Err("Choisissez la suite donnée.".into());
    }
    let motif = motif.trim();
    if motif.is_empty() || motif.chars().count() > 600 {
        return Err("Motivez la décision (600 caractères au plus).".into());
    }
    Ok((decision.to_string(), motif.to_string()))
}

pub fn valider_observation(observation: &str) -> Result<Option<String>, String> {
    let o = observation.trim();
    if o.chars().count() > 400 {
        return Err("L'observation fait 400 caractères au plus.".into());
    }
    Ok((!o.is_empty()).then(|| o.to_string()))
}

// ── EX10 : oraux ───────────────────────────────────────────────────────────────────────────────

pub fn libelle_etat_passage(e: &str) -> &'static str {
    match e {
        "planifie" => "Planifié",
        "passe" | "fait" => "Passé",
        "absent" => "Absent",
        _ => "À suivre",
    }
}

pub fn ton_etat_passage(e: &str) -> TonEtat {
    match e {
        "passe" | "fait" => TonEtat::Ok,
        "absent" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_etat_sujet(e: &str) -> &'static str {
    match e {
        "declare" => "À examiner",
        "valide" => "Validé",
        "refuse" => "Refusé",
        _ => "État inconnu",
    }
}

pub fn valider_jury(libelle: &str, membres: &[Uuid]) -> Result<(String, Vec<Uuid>), String> {
    let libelle = libelle.trim();
    if libelle.is_empty() || libelle.chars().count() > 120 {
        return Err("Nommez le jury (120 caractères au plus).".into());
    }
    let mut m = membres.to_vec();
    m.sort();
    m.dedup();
    if m.len() < 2 {
        return Err("Un jury compte deux membres du personnel au moins.".into());
    }
    Ok((libelle.to_string(), m))
}

fn instant(jour: &str, heure: &str, quoi: &str) -> Result<chrono::DateTime<chrono::Utc>, String> {
    let j = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| format!("Saisissez le jour ({quoi})."))?;
    let h = NaiveTime::parse_from_str(heure.trim(), "%H:%M")
        .map_err(|_| format!("Saisissez l'heure ({quoi})."))?;
    Ok(paris_vers_utc(NaiveDateTime::new(j, h)))
}

fn optionnel(s: &str) -> Result<Option<Uuid>, String> {
    match s.trim() {
        "" => Ok(None),
        v => v
            .parse::<Uuid>()
            .map(Some)
            .map_err(|_| "Salle invalide.".to_string()),
    }
}

pub fn valider_passage_oral(
    candidat: &str,
    jury: &str,
    salle: &str,
    jour: &str,
    debut: &str,
    fin: &str,
) -> Result<NouveauPassageOralDto, String> {
    let candidat_id = candidat
        .parse::<Uuid>()
        .map_err(|_| "Choisissez le candidat.".to_string())?;
    let jury_id = jury
        .parse::<Uuid>()
        .map_err(|_| "Choisissez le jury.".to_string())?;
    let d = instant(jour, debut, "début")?;
    let f = instant(jour, fin, "fin")?;
    if f <= d {
        return Err("La fin doit suivre le début.".into());
    }
    Ok(NouveauPassageOralDto {
        candidat_id,
        jury_id,
        salle_epreuve_id: optionnel(salle)?,
        debut: d,
        fin: f,
    })
}

pub fn valider_planning(
    jury: &str,
    salle: &str,
    jour: &str,
    debut: &str,
    duree: &str,
    pause: &str,
) -> Result<DemandePlanningDto, String> {
    let jury_id = jury
        .parse::<Uuid>()
        .map_err(|_| "Choisissez le jury.".to_string())?;
    let duree_minutes = duree
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|d| (5..=120).contains(d))
        .ok_or_else(|| "Durée d'un passage : 5 à 120 minutes.".to_string())?;
    let pause_minutes = match pause.trim() {
        "" => 0,
        p => p
            .parse::<i64>()
            .ok()
            .filter(|p| (0..=60).contains(p))
            .ok_or_else(|| "Pause entre deux passages : 0 à 60 minutes.".to_string())?,
    };
    Ok(DemandePlanningDto {
        jury_id,
        salle_epreuve_id: optionnel(salle)?,
        debut: instant(jour, debut, "premier passage")?,
        duree_minutes,
        pause_minutes,
    })
}

/// Note saisie « 14,5 » ou « 14.5 », entre 0 et 20. L'écran ne propose jamais de note (R-EX27).
pub fn valider_note(
    note: &str,
    appreciation: &str,
    motif_correction: &str,
    verrouille: bool,
) -> Result<NouvelleNoteOralDto, String> {
    let n = note
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && (0.0..=20.0).contains(n))
        .ok_or_else(|| "La note est un nombre entre 0 et 20.".to_string())?;
    let app = appreciation.trim();
    if app.chars().count() > 500 {
        return Err("L'appréciation fait 500 caractères au plus.".into());
    }
    let motif = motif_correction.trim();
    if motif.chars().count() > 300 {
        return Err("Le motif de correction fait 300 caractères au plus.".into());
    }
    if verrouille && motif.is_empty() {
        return Err("Passage verrouillé : une correction se motive (nouvelle version).".into());
    }
    Ok(NouvelleNoteOralDto {
        note: Some((n * 100.0).round() / 100.0),
        appreciation: (!app.is_empty()).then(|| app.to_string()),
        motif_correction: (!motif.is_empty()).then(|| motif.to_string()),
    })
}

pub fn formater_note(n: f64) -> String {
    format!("{n:.2}").replace('.', ",")
}

// ── EX11 : CCF, chef-d'œuvre ───────────────────────────────────────────────────────────────────

pub fn libelle_genre(g: &str) -> &'static str {
    match g {
        "ccf" => "Contrôle en cours de formation",
        "chef_oeuvre_elaboration" => "Chef-d'œuvre : élaboration",
        "chef_oeuvre_oral" => "Chef-d'œuvre : oral",
        _ => "Situation",
    }
}

pub fn options_genre() -> Vec<(String, String)> {
    ["ccf", "chef_oeuvre_elaboration", "chef_oeuvre_oral"]
        .iter()
        .map(|g| ((*g).to_string(), libelle_genre(g).to_string()))
        .collect()
}

pub fn libelle_etat_situation(s: &SituationDto) -> &'static str {
    match s.etat.as_str() {
        "prevue" => "Prévue",
        "pv_arrete" if s.transmission_declaree_le.is_some() => "PV arrêté, transmission déclarée",
        "pv_arrete" => "PV arrêté",
        _ => "Situation",
    }
}

pub fn ton_etat_situation(s: &SituationDto) -> TonEtat {
    match s.etat.as_str() {
        "prevue" if s.candidats_manquants > 0 => TonEtat::Avertissement,
        "prevue" => TonEtat::Info,
        "pv_arrete" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    }
}

/// Une ligne par critère : « Libellé ; maximum ». Total des maximums = 20 n'est pas imposé (le serveur ramène sur 20).
pub fn lire_criteres(texte: &str) -> Result<Vec<CritereGrilleDto>, String> {
    let mut v = Vec::new();
    for ligne in texte.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (lib, max) = ligne
            .rsplit_once(';')
            .ok_or_else(|| format!("« {ligne} » : écrivez « libellé ; maximum »."))?;
        let maximum = max
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|m| m.is_finite() && *m > 0.0 && *m <= 100.0)
            .ok_or_else(|| format!("« {ligne} » : le maximum est un nombre positif."))?;
        let lib = lib.trim();
        if lib.is_empty() || lib.chars().count() > 160 {
            return Err(format!("« {ligne} » : libellé de 1 à 160 caractères."));
        }
        v.push(CritereGrilleDto {
            libelle: lib.to_string(),
            maximum,
        });
    }
    if v.len() > 20 {
        return Err("Une grille compte 20 critères au plus.".into());
    }
    if v.is_empty() {
        return Err("Donnez au moins un critère à la grille.".into());
    }
    Ok(v)
}

/// Champs saisis du formulaire « nouvelle situation ».
pub struct SaisieSituation<'a> {
    pub genre: &'a str,
    pub libelle: &'a str,
    pub discipline: &'a str,
    pub jour: &'a str,
    pub heure: &'a str,
    pub grille: &'a str,
    pub evaluateurs: &'a [Uuid],
    pub remplace: &'a str,
}

pub fn valider_situation(s: &SaisieSituation<'_>) -> Result<NouvelleSituationDto, String> {
    let SaisieSituation {
        genre,
        libelle,
        discipline,
        jour,
        heure,
        grille,
        evaluateurs,
        remplace,
    } = *s;
    if !options_genre().iter().any(|(g, _)| g == genre) {
        return Err("Choisissez le type de situation.".into());
    }
    let libelle = libelle.trim();
    if libelle.is_empty() || libelle.chars().count() > 160 {
        return Err("Nommez la situation (160 caractères au plus).".into());
    }
    let discipline = discipline.trim();
    let valide = (2..=40).contains(&discipline.len())
        && discipline.as_bytes()[0].is_ascii_lowercase()
        && discipline
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if !valide {
        return Err("Discipline : code en minuscules sans accent (ex. eps).".into());
    }
    let mut ev = evaluateurs.to_vec();
    ev.sort();
    ev.dedup();
    if ev.is_empty() {
        return Err("Désignez au moins un évaluateur habilité.".into());
    }
    Ok(NouvelleSituationDto {
        genre: Some(genre.to_string()),
        libelle: libelle.to_string(),
        discipline: discipline.to_string(),
        prevue_le: instant(jour, heure, "de la situation")?,
        remplace_id: optionnel(remplace)
            .map_err(|_| "Situation remplacée invalide.".to_string())?,
        criteres: lire_criteres(grille)?,
        evaluateurs: ev,
    })
}

/// Points saisis pour chaque critère, dans l'ordre de la grille ; chacun entre 0 et son maximum.
pub fn valider_points(
    criteres: &[CritereDto],
    saisies: &[String],
) -> Result<Vec<(Uuid, f64)>, String> {
    if criteres.len() != saisies.len() {
        return Err("Grille incomplète : un nombre de points pour chaque critère.".into());
    }
    criteres
        .iter()
        .zip(saisies)
        .map(|(c, s)| {
            s.trim()
                .replace(',', ".")
                .parse::<f64>()
                .ok()
                .filter(|p| p.is_finite() && *p >= 0.0 && *p <= c.maximum)
                .map(|p| (c.id, p))
                .ok_or_else(|| format!("« {} » : de 0 à {}.", c.libelle, formater_note(c.maximum)))
        })
        .collect()
}

pub fn valider_motif_decision(motif: &str) -> Result<Option<String>, String> {
    let m = motif.trim();
    if m.is_empty() {
        return Err("Une absence justifiée ou une dispense se motive (décision seulement, aucune pièce médicale).".into());
    }
    if m.chars().count() > 300 {
        return Err("Le motif fait 300 caractères au plus.".into());
    }
    Ok(Some(m.to_string()))
}

pub fn valider_habilitation(
    discipline: &str,
    du: &str,
    au: &str,
) -> Result<(String, NaiveDate, Option<NaiveDate>), String> {
    let d = discipline.trim();
    if !(2..=40).contains(&d.len())
        || !d.as_bytes()[0].is_ascii_lowercase()
        || !d
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err("Discipline : code en minuscules sans accent (ex. eps).".into());
    }
    let du = NaiveDate::parse_from_str(du.trim(), "%Y-%m-%d")
        .map_err(|_| "Saisissez le début de validité.".to_string())?;
    let au = match au.trim() {
        "" => None,
        a => Some(
            NaiveDate::parse_from_str(a, "%Y-%m-%d")
                .map_err(|_| "Fin de validité invalide.".to_string())?,
        ),
    };
    if au.is_some_and(|a| a < du) {
        return Err("La fin précède le début.".into());
    }
    Ok((d.to_string(), du, au))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn sit(
        genre: &str,
        libelle: &str,
        discipline: &str,
        jour: &str,
        heure: &str,
        grille: &str,
        evaluateurs: &[Uuid],
        remplace: &str,
    ) -> Result<NouvelleSituationDto, String> {
        valider_situation(&SaisieSituation {
            genre,
            libelle,
            discipline,
            jour,
            heure,
            grille,
            evaluateurs,
            remplace,
        })
    }

    fn u(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn fraude(etat: &str, transmise: bool) -> FraudeDto {
        FraudeDto {
            id: u(1),
            epreuve_id: u(2),
            salle_epreuve_id: u(3),
            candidat_id: u(4),
            etat: etat.into(),
            note_suspendue: true,
            declare_par: u(5),
            declare_le: chrono::DateTime::UNIX_EPOCH,
            rapporte_le: None,
            transmission_declaree_le: transmise.then_some(chrono::DateTime::UNIX_EPOCH),
            decision: None,
            clos_le: None,
        }
    }

    #[test]
    fn la_cloture_exige_le_rapport_et_la_transmission_n_est_pas_une_preuve() {
        let a = actions_fraude(&fraude("constate", false));
        assert!(a.rapport && !a.decision && !a.transmission && !a.signature);
        let a = actions_fraude(&fraude("rapporte", false));
        assert!(!a.rapport && a.decision && a.transmission && a.signature);
        let a = actions_fraude(&fraude("rapporte", true));
        assert!(!a.transmission);
        let a = actions_fraude(&fraude("clos", false));
        assert!(!a.decision && !a.signature && a.transmission);
    }

    #[test]
    fn aucune_suite_ne_s_appelle_sanction() {
        for (c, l) in options_decision() {
            assert!(
                !c.contains("sanction") && !l.to_lowercase().contains("sanction"),
                "{c}"
            );
        }
        assert!(valider_decision("sanction", "x").is_err());
        assert!(valider_decision("maintien", "  ").is_err());
        assert!(valider_decision("sans_suite", "Faits non établis").is_ok());
    }

    #[test]
    fn declaration_demande_des_faits_et_pas_de_qualification() {
        let s = u(1).to_string();
        let c = u(2).to_string();
        assert!(valider_declaration(&s, &c, "court", "", "").is_err());
        assert!(valider_declaration("", &c, "Téléphone sorti de la poche", "", "").is_err());
        let ok = valider_declaration(&s, &c, "Téléphone sorti de la poche", " ", "").unwrap();
        assert!(ok.pieces_saisies.is_none() && ok.temoins.is_empty());
    }

    #[test]
    fn empreinte_sha256_de_64_caracteres_stable() {
        let e = empreinte_rapport("abc");
        assert_eq!(e.len(), 64);
        assert_eq!(
            e,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(empreinte_rapport("  abc \n"), e);
        assert!(valider_rapport("PV-12", "trop court").is_err());
        assert!(valider_rapport("", "un rapport suffisamment long pour être valide").is_err());
    }

    #[test]
    fn un_jury_compte_deux_membres_distincts() {
        assert!(valider_jury("Jury A", &[u(1)]).is_err());
        assert!(valider_jury("Jury A", &[u(1), u(1)]).is_err());
        assert_eq!(
            valider_jury("Jury A", &[u(2), u(1)]).unwrap().1,
            vec![u(1), u(2)]
        );
    }

    #[test]
    fn passage_oral_controle_horaires_et_salle() {
        let (c, j) = (u(1).to_string(), u(2).to_string());
        assert!(valider_passage_oral(&c, &j, "", "2027-06-10", "10:00", "09:00").is_err());
        assert!(valider_passage_oral(&c, &j, "x", "2027-06-10", "09:00", "09:20").is_err());
        let p = valider_passage_oral(&c, &j, "", "2027-06-10", "09:00", "09:20").unwrap();
        assert!(p.salle_epreuve_id.is_none() && p.fin > p.debut);
    }

    #[test]
    fn note_orale_bornee_et_correction_motivee_apres_verrou() {
        assert!(valider_note("21", "", "", false).is_err());
        assert!(valider_note("abc", "", "", false).is_err());
        assert!(valider_note("-1", "", "", false).is_err());
        assert_eq!(
            valider_note("14,5", "", "", false).unwrap().note,
            Some(14.5)
        );
        assert!(valider_note("14", "", "", true).is_err());
        assert!(valider_note("14", "", "Erreur de saisie", true).is_ok());
        assert_eq!(formater_note(14.5), "14,50");
    }

    #[test]
    fn planning_borne_la_duree() {
        let j = u(1).to_string();
        assert!(valider_planning(&j, "", "2027-06-10", "08:00", "0", "").is_err());
        assert!(valider_planning(&j, "", "2027-06-10", "08:00", "4", "").is_err());
        assert!(valider_planning(&j, "", "2027-06-10", "08:00", "20", "61").is_err());
        assert_eq!(libelle_etat_passage("planifie"), "Planifié");
        assert!(valider_planning(&j, "", "2027-06-10", "08:00", "20", "130").is_err());
        let p = valider_planning(&j, "", "2027-06-10", "08:00", "20", "").unwrap();
        assert_eq!((p.duree_minutes, p.pause_minutes), (20, 0));
    }

    #[test]
    fn grille_de_ccf() {
        assert!(lire_criteres("").is_err());
        assert!(lire_criteres("Sans maximum").is_err());
        assert!(lire_criteres("Technique ; 0").is_err());
        let g = lire_criteres("Technique ; 12\nOral ; 8,5\n\n").unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[1].maximum, 8.5);
        assert!(sit(
            "ccf",
            "Situation 1",
            "EPS",
            "2027-03-01",
            "09:00",
            "A;5",
            &[u(1)],
            ""
        )
        .is_err());
        assert!(sit(
            "ccf",
            "Situation 1",
            "eps",
            "2027-03-01",
            "09:00",
            "A;5",
            &[],
            ""
        )
        .is_err());
        assert!(sit(
            "ccf",
            "Situation 1",
            "eps",
            "2027-03-01",
            "09:00",
            "A;5",
            &[u(1)],
            ""
        )
        .is_ok());
        assert!(sit(
            "autre",
            "S",
            "eps",
            "2027-03-01",
            "09:00",
            "A;5",
            &[u(1)],
            ""
        )
        .is_err());
    }

    #[test]
    fn points_dans_la_grille() {
        let g = vec![
            CritereDto {
                id: u(1),
                libelle: "Technique".into(),
                maximum: 12.0,
            },
            CritereDto {
                id: u(2),
                libelle: "Oral".into(),
                maximum: 8.0,
            },
        ];
        assert!(valider_points(&g, &["10".into()]).is_err());
        assert!(valider_points(&g, &["13".into(), "5".into()]).is_err());
        assert!(valider_points(&g, &["x".into(), "5".into()]).is_err());
        assert_eq!(
            valider_points(&g, &["11,5".into(), "8".into()]).unwrap(),
            vec![(u(1), 11.5), (u(2), 8.0)]
        );
    }

    #[test]
    fn absence_justifiee_et_habilitation() {
        assert!(valider_motif_decision(" ").is_err());
        assert!(valider_motif_decision("Absence admise par la direction").is_ok());
        assert!(valider_habilitation("EPS", "2027-01-01", "").is_err());
        assert!(valider_habilitation("eps", "2027-02-01", "2027-01-01").is_err());
        let (_, du, au) = valider_habilitation("eps", "2027-01-01", "").unwrap();
        assert_eq!(du.to_string(), "2027-01-01");
        assert!(au.is_none());
    }
}
