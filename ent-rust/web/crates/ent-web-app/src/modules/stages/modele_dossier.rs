//! Logique d'écran pure du dossier de stage (socle 39, lot ST1 (b)), sans Leptos ni réseau, testée en natif.
//!
//! Aucune règle réglementaire ici : l'âge jour par jour, les durées, la nuit, le repos, les jours fériés, les
//! exigences et les transitions sont décidés et calculés par le serveur (`domain-eleve::stage_dossier`). L'écran
//! dit les états et les contrôles en mots simples, convertit les heures saisies en minutes, prépare les corps et
//! propose les gestes d'après l'état ; le serveur tranche et son refus est affiché tel quel.

use chrono::NaiveDate;
use ent_types::stages::{
    ControleStageDto, CreerStageBody, DefinirActivitesBody, DefinirHorairesBody,
    ExceptionHoraireDto, JourTypeDto, ModifierStageBody, PlageStageDto, StageDto,
    TransitionStageBody, ETATS_STAGE, TRANSITIONS_STAGE,
};
use uuid::Uuid;

pub fn libelle_etat_stage(code: &str) -> String {
    ETATS_STAGE
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

/// Ton d'un badge : `ok`, `info`, `alerte`, `neutre`.
pub fn ton_etat_stage(code: &str) -> &'static str {
    match code {
        "signe" | "en_cours" | "termine" | "evalue" | "clos" => "ok",
        "trouve" | "en_preparation" | "a_valider" | "a_signer" => "info",
        "a_corriger" | "interrompu" | "rompu" | "annule" => "alerte",
        _ => "neutre",
    }
}

/// `540` → `09:00` ; `1440` → `24:00`.
pub fn minutes_en_texte(m: u16) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// `09:00` → `540` ; `24:00` → `1440` ; tout le reste → `None`.
pub fn texte_en_minutes(t: &str) -> Option<u16> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (m < 60 && (h < 24 || (h == 24 && m == 0))).then_some(h * 60 + m)
}

pub fn libelle_jour(j: u8) -> &'static str {
    ent_types::stages::JOURS_SEMAINE
        .iter()
        .find(|(n, _)| *n == j)
        .map_or("?", |(_, l)| *l)
}

pub fn libelle_exigence(code: &str) -> &'static str {
    match code {
        "organisme" => "Organisme d'accueil identifié",
        "site" => "Lieu du stage (site)",
        "tuteur" => "Tuteur désigné, avec un moyen de le joindre",
        "referent" => "Enseignant référent désigné",
        "dates" => "Dates du stage",
        "periode" => "Période de stage publiée",
        "horaires" => "Horaires conformes à la réglementation",
        "assurance" => "Assurance de l'établissement renseignée",
        "activites" => "Activités confiées",
        "travaux_reglementes" => "Travaux réglementés autorisés pour ce stage",
        "derogation_etablissement" => "Dérogation de l'établissement pour les travaux réglementés",
        "derogation_organisme" => "Dérogation de l'organisme pour les travaux réglementés",
        "aptitude" => "Avis d'aptitude",
        "habilitation_electrique" => "Habilitation électrique et carnet de formation",
        "gratification" => "Clause de gratification",
        "plafond_six_mois" => "Six mois au plus dans le même organisme",
        _ => "Autre exigence",
    }
}

pub fn libelle_statut_exigence(statut: &str) -> &'static str {
    match statut {
        "remplie" => "Fait",
        "bloquante" => "Bloquant",
        "sans_objet" => "Sans objet",
        "derogee" => "Dérogé",
        _ => "À faire",
    }
}

/// Ton d'une exigence : `ok`, `alerte` (bloquante), `neutre`.
pub fn ton_statut_exigence(statut: &str) -> &'static str {
    match statut {
        "remplie" => "ok",
        "bloquante" => "alerte",
        _ => "neutre",
    }
}

fn pluriel(n: u32) -> String {
    if n > 1 {
        format!("{n} jours")
    } else {
        "1 jour".to_string()
    }
}

/// Phrase d'un contrôle réglementaire, sans jargon (le texte de loi reste côté serveur).
pub fn phrase_controle(c: &ControleStageDto) -> String {
    let regle = match c.code.as_str() {
        "age_minimal" => "L'élève n'a pas l'âge minimal pour ce type de stage (14 ans, sauf observation).",
        "duree_quotidienne" => "Plus de 8 heures de présence dans la journée pour un mineur.",
        "duree_hebdomadaire" => "Plus de 35 heures de présence dans la semaine pour un mineur.",
        "pause" => "Plus de 4 h 30 de présence d'affilée : une pause de 30 minutes est obligatoire.",
        "nuit" => "Présence de nuit (avant 6 h, ou après 20 h avant 16 ans, après 22 h de 16 à 18 ans).",
        "dimanche" => "Un mineur ne travaille pas le dimanche.",
        "jour_ferie" => "Un mineur ne travaille pas un jour férié.",
        "repos_quotidien" => "Repos entre deux journées trop court (14 h avant 16 ans, 12 h de 16 à 18 ans).",
        "repos_hebdomadaire" => "Il faut deux jours de repos consécutifs, dimanche compris.",
        "duree_quotidienne_etablissement" => "Plus de 7 heures dans la journée : plus que la pratique de l'établissement avant 15 ans.",
        "duree_hebdomadaire_etablissement" => "Plus de 30 heures dans la semaine : plus que la pratique de l'établissement avant 15 ans.",
        "hors_periode" => "Des horaires tombent en dehors de la période de stage.",
        "duree_quotidienne_majeur" => "Plus de 10 heures dans la journée.",
        "travaux_observation" => "Aucun travail réglementé pendant une séquence d'observation.",
        "travaux_age" => "Les travaux réglementés sont interdits avant 15 ans.",
        "derogation_etablissement" => "Aucune déclaration de dérogation de l'établissement en cours de validité au premier jour.",
        "derogation_etablissement_expire" => "La dérogation de l'établissement expire pendant le stage : plus de travaux réglementés ensuite.",
        "derogation_organisme" => "Aucune déclaration de dérogation de l'organisme en cours de validité au premier jour.",
        "derogation_organisme_expire" => "La dérogation de l'organisme expire pendant le stage : plus de travaux réglementés ensuite.",
        "aptitude" => "Pas d'avis d'aptitude favorable et valide au premier jour.",
        "aptitude_expire" => "L'avis d'aptitude expire pendant le stage.",
        "habilitation_electrique" => "Habilitation électrique avec carnet de formation manquante ou échue.",
        "habilitation_expire" => "L'habilitation électrique expire pendant le stage.",
        "gratification_seuil" => "Le cumul chez cet organisme approche du seuil de gratification (plus de 44 jours).",
        "gratification_sans_clause" => "Plus de 44 jours chez cet organisme sur l'année : la gratification est obligatoire.",
        "gratification_hausse" => "Le minimum légal augmente pendant le stage : la convention doit prévoir la hausse.",
        "gratification_sous_minimum" => "Le montant de la gratification est sous le minimum légal.",
        "plafond_six_mois" => "Plus de six mois chez le même organisme sur l'année.",
        "quota_referent" => "L'enseignant référent dépasse le nombre de stagiaires fixé.",
        "quota_organisme" => "L'organisme dépasse le nombre de stagiaires fixé.",
        "stage_proche" => "Le tuteur ou le signataire de l'organisme est un responsable de l'élève.",
        "naissance_inconnue" => "La date de naissance de l'élève manque : les contrôles supposent le cas le plus strict.",
        _ => "Contrôle à vérifier.",
    };
    match (c.premier_jour, c.nb_jours) {
        (Some(j), n) if n > 0 => {
            format!("{regle} ({}, dès le {}).", pluriel(n), j.format("%d/%m/%Y"))
        }
        _ => regle.to_string(),
    }
}

pub fn est_bloquant(c: &ControleStageDto) -> bool {
    c.niveau == "bloquant"
}

/// Gestes proposés d'après l'état (le serveur reste seul juge de la transition).
pub fn gestes_transition(etat: &str) -> Vec<(&'static str, &'static str)> {
    let vers: &[&str] = match etat {
        "trouve" => &["en_preparation", "annule"],
        "en_preparation" => &["a_valider", "annule"],
        "a_valider" => &["a_corriger", "annule"],
        "a_corriger" => &["a_valider", "annule"],
        "recherche" | "a_signer" | "signe" => &["annule"],
        _ => &[],
    };
    TRANSITIONS_STAGE
        .iter()
        .copied()
        .filter(|(c, _)| vers.contains(c))
        .collect()
}

pub fn motif_requis(vers: &str) -> bool {
    matches!(vers, "a_corriger" | "annule")
}

/// Le dossier se modifie dans ces états ; ensuite il faut le renvoyer pour correction.
pub fn est_modifiable(etat: &str) -> bool {
    matches!(
        etat,
        "recherche" | "trouve" | "en_preparation" | "a_corriger"
    )
}

const MOTIF_MAX: usize = 500;
const ACTIVITE_MAX: usize = 300;
const ACTIVITES_MAX: usize = 50;

fn date(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok()
}

fn uuid(t: &str) -> Option<Uuid> {
    Uuid::parse_str(t.trim()).ok()
}

fn dates(du: &str, au: &str) -> Result<(Option<NaiveDate>, Option<NaiveDate>), &'static str> {
    match (du.trim().is_empty(), au.trim().is_empty()) {
        (true, true) => Ok((None, None)),
        (false, false) => {
            let (d, a) = (
                date(du).ok_or("La date de début est invalide.")?,
                date(au).ok_or("La date de fin est invalide.")?,
            );
            if a < d {
                return Err("La date de fin précède la date de début.");
            }
            Ok((Some(d), Some(a)))
        }
        _ => Err("Renseignez les deux dates du stage, ou aucune."),
    }
}

/// La fiche telle que saisie (identifiants en texte, vide = non renseigné).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieFiche {
    pub periode: String,
    pub organisme: String,
    pub site: String,
    pub tuteur: String,
    pub signataire: String,
    pub referent: String,
    pub du: String,
    pub au: String,
    pub suivi: String,
    pub travaux_reglementes: bool,
}

pub fn corps_fiche(version: i32, s: &SaisieFiche) -> Result<ModifierStageBody, &'static str> {
    let (du, au) = dates(&s.du, &s.au)?;
    let id = |t: &str| -> Result<Option<Uuid>, ()> {
        if t.trim().is_empty() {
            Ok(None)
        } else {
            uuid(t).map(Some).ok_or(())
        }
    };
    Ok(ModifierStageBody {
        version,
        periode_id: id(&s.periode).map_err(|()| "La période choisie est invalide.")?,
        entreprise_id: id(&s.organisme).map_err(|()| "L'organisme choisi est invalide.")?,
        site_id: id(&s.site).map_err(|()| "Le site choisi est invalide.")?,
        tuteur_contact_id: id(&s.tuteur).map_err(|()| "Le tuteur choisi est invalide.")?,
        signataire_contact_id: id(&s.signataire)
            .map_err(|()| "Le signataire choisi est invalide.")?,
        referent_personne_id: id(&s.referent).map_err(|()| "Le référent choisi est invalide.")?,
        du,
        au,
        suivi_mode: Some(s.suivi.trim().to_string()).filter(|m| !m.is_empty()),
        travaux_reglementes: s.travaux_reglementes,
    })
}

/// Préremplit la saisie depuis le dossier lu.
pub fn saisie_depuis(d: &StageDto) -> SaisieFiche {
    let t = |u: Option<Uuid>| u.map(|u| u.to_string()).unwrap_or_default();
    SaisieFiche {
        periode: t(d.periode_id),
        organisme: t(d.entreprise_id),
        site: t(d.site_id),
        tuteur: t(d.tuteur_contact_id),
        signataire: t(d.signataire_contact_id),
        referent: t(d.referent_personne_id),
        du: d
            .du
            .map(|x| x.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
        au: d
            .au
            .map(|x| x.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
        suivi: d.suivi_mode.clone().unwrap_or_default(),
        travaux_reglementes: d.travaux_reglementes,
    }
}

/// Création : l'élève et la période (le dispositif en découle). Le reste se complète dans le dossier.
pub fn corps_creer_dossier(
    eleve: Option<Uuid>,
    periode: &str,
) -> Result<CreerStageBody, &'static str> {
    let eleve_id = eleve.ok_or("Choisissez l'élève.")?;
    let periode_id = if periode.trim().is_empty() {
        return Err("Choisissez la période de stage.");
    } else {
        Some(uuid(periode).ok_or("La période choisie est invalide.")?)
    };
    Ok(CreerStageBody {
        eleve_id,
        periode_id,
        dispositif_code: None,
        entreprise_id: None,
        site_id: None,
        tuteur_contact_id: None,
        signataire_contact_id: None,
        referent_personne_id: None,
        du: None,
        au: None,
        suivi_mode: None,
        travaux_reglementes: false,
    })
}

/// Un jour de la semaine type tel que saisi : deux plages (matin, après-midi), texte `HH:MM` ou vide.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieJour {
    pub jour: u8,
    pub plages: [(String, String); 2],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieException {
    pub jour: String,
    pub non_travaille: bool,
    pub plages: [(String, String); 2],
}

fn plages(brutes: &[(String, String)]) -> Result<Vec<PlageStageDto>, &'static str> {
    let mut v = Vec::new();
    for (d, f) in brutes {
        match (d.trim().is_empty(), f.trim().is_empty()) {
            (true, true) => {}
            (false, false) => {
                let (d, f) = (
                    texte_en_minutes(d).ok_or("Une heure de début est invalide (HH:MM).")?,
                    texte_en_minutes(f).ok_or("Une heure de fin est invalide (HH:MM).")?,
                );
                if f <= d {
                    return Err("Une heure de fin doit suivre l'heure de début.");
                }
                v.push(PlageStageDto {
                    debut_min: d,
                    fin_min: f,
                });
            }
            _ => return Err("Complétez l'heure de début et l'heure de fin de chaque plage."),
        }
    }
    v.sort_by_key(|p| p.debut_min);
    if v.windows(2).any(|w| w[0].fin_min > w[1].debut_min) {
        return Err("Les plages d'une même journée se chevauchent.");
    }
    Ok(v)
}

pub fn corps_horaires(
    version: i32,
    semaine: &[SaisieJour],
    exceptions: &[SaisieException],
) -> Result<DefinirHorairesBody, &'static str> {
    let mut type_ = Vec::new();
    for j in semaine {
        let p = plages(&j.plages)?;
        if !p.is_empty() {
            type_.push(JourTypeDto {
                jour_semaine: j.jour,
                plages: p,
            });
        }
    }
    let mut exc = Vec::new();
    for e in exceptions {
        let jour = date(&e.jour).ok_or("La date d'une exception est invalide.")?;
        if exc.iter().any(|x: &ExceptionHoraireDto| x.jour == jour) {
            return Err("Une date ne peut avoir qu'une exception.");
        }
        let p = if e.non_travaille {
            Vec::new()
        } else {
            plages(&e.plages)?
        };
        if !e.non_travaille && p.is_empty() {
            return Err("Une exception sans horaire doit être marquée « jour non travaillé ».");
        }
        exc.push(ExceptionHoraireDto { jour, plages: p });
    }
    exc.sort_by_key(|e| e.jour);
    Ok(DefinirHorairesBody {
        version,
        semaine_type: type_,
        exceptions: exc,
    })
}

/// Préremplit les sept jours depuis le dossier (un jour absent = vide).
pub fn semaine_depuis(d: &StageDto) -> Vec<SaisieJour> {
    (1..=7u8)
        .map(|j| {
            let mut s = SaisieJour {
                jour: j,
                ..Default::default()
            };
            if let Some(t) = d.horaires.semaine_type.iter().find(|t| t.jour_semaine == j) {
                for (i, p) in t.plages.iter().take(2).enumerate() {
                    s.plages[i] = (minutes_en_texte(p.debut_min), minutes_en_texte(p.fin_min));
                }
            }
            s
        })
        .collect()
}

pub fn exceptions_depuis(d: &StageDto) -> Vec<SaisieException> {
    d.horaires
        .exceptions
        .iter()
        .map(|e| {
            let mut s = SaisieException {
                jour: e.jour.format("%Y-%m-%d").to_string(),
                non_travaille: e.plages.is_empty(),
                ..Default::default()
            };
            for (i, p) in e.plages.iter().take(2).enumerate() {
                s.plages[i] = (minutes_en_texte(p.debut_min), minutes_en_texte(p.fin_min));
            }
            s
        })
        .collect()
}

/// Résumé d'une journée : `09:00–12:00, 13:00–17:00 (7 h)`.
pub fn phrase_plages(p: &[PlageStageDto]) -> String {
    if p.is_empty() {
        return "Pas de stage".to_string();
    }
    let total: u32 = p.iter().map(|x| u32::from(x.fin_min - x.debut_min)).sum();
    let liste: Vec<String> = p
        .iter()
        .map(|x| {
            format!(
                "{}–{}",
                minutes_en_texte(x.debut_min),
                minutes_en_texte(x.fin_min)
            )
        })
        .collect();
    format!(
        "{} ({} h{})",
        liste.join(", "),
        total / 60,
        if total.is_multiple_of(60) {
            String::new()
        } else {
            format!(" {:02}", total % 60)
        }
    )
}

/// Activités : une par ligne ; vides ignorées, bornes vérifiées avant envoi.
pub fn corps_activites(version: i32, texte: &str) -> Result<DefinirActivitesBody, &'static str> {
    let activites: Vec<String> = texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    if activites.len() > ACTIVITES_MAX {
        return Err("Cinquante activités au plus.");
    }
    if activites.iter().any(|a| a.chars().count() > ACTIVITE_MAX) {
        return Err("Une activité ne dépasse pas 300 caractères.");
    }
    Ok(DefinirActivitesBody { version, activites })
}

pub fn corps_transition(
    version: i32,
    vers: &str,
    motif: &str,
) -> Result<TransitionStageBody, &'static str> {
    let motif = motif.trim();
    if motif_requis(vers) && motif.is_empty() {
        return Err("Indiquez le motif.");
    }
    if motif.chars().count() > MOTIF_MAX {
        return Err("Le motif ne dépasse pas 500 caractères.");
    }
    Ok(TransitionStageBody {
        version,
        vers: vers.to_string(),
        motif: Some(motif.to_string()).filter(|m| !m.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn heures_et_minutes() {
        assert_eq!(minutes_en_texte(540), "09:00");
        assert_eq!(minutes_en_texte(1440), "24:00");
        assert_eq!(texte_en_minutes("09:30"), Some(570));
        assert_eq!(texte_en_minutes("24:00"), Some(1440));
        assert_eq!(texte_en_minutes("24:01"), None);
        assert_eq!(texte_en_minutes("9h"), None);
        assert_eq!(texte_en_minutes("12:60"), None);
    }

    #[test]
    fn etats_gestes_et_motifs() {
        assert_eq!(libelle_etat_stage("a_valider"), "À valider");
        assert_eq!(ton_etat_stage("annule"), "alerte");
        let g: Vec<&str> = gestes_transition("a_corriger")
            .iter()
            .map(|(c, _)| *c)
            .collect();
        assert_eq!(g, ["a_valider", "annule"]);
        assert!(gestes_transition("clos").is_empty());
        assert!(motif_requis("annule") && !motif_requis("a_valider"));
        assert!(est_modifiable("a_corriger") && !est_modifiable("a_valider"));
    }

    #[test]
    fn controle_dit_les_jours() {
        let c = ControleStageDto {
            code: "dimanche".into(),
            niveau: "bloquant".into(),
            premier_jour: Some(d(2027, 2, 7)),
            nb_jours: 2,
        };
        let p = phrase_controle(&c);
        assert!(
            p.contains("dimanche") && p.contains("2 jours") && p.contains("07/02/2027"),
            "{p}"
        );
        assert!(est_bloquant(&c));
        let inconnu = ControleStageDto {
            code: "zzz".into(),
            niveau: "alerte".into(),
            premier_jour: None,
            nb_jours: 0,
        };
        assert_eq!(phrase_controle(&inconnu), "Contrôle à vérifier.");
    }

    #[test]
    fn fiche_dates_et_identifiants() {
        let mut s = SaisieFiche {
            du: "2027-02-01".into(),
            au: "2027-02-05".into(),
            ..Default::default()
        };
        let b = corps_fiche(3, &s).unwrap();
        assert_eq!(
            (b.version, b.du, b.au, b.entreprise_id),
            (3, Some(d(2027, 2, 1)), Some(d(2027, 2, 5)), None)
        );
        s.au = "2027-01-01".into();
        assert!(corps_fiche(3, &s).is_err());
        s.au = String::new();
        assert!(corps_fiche(3, &s).is_err(), "une seule date");
        s = SaisieFiche {
            organisme: "pas-un-uuid".into(),
            ..Default::default()
        };
        assert!(corps_fiche(1, &s).is_err());
        let vide = corps_fiche(1, &SaisieFiche::default()).unwrap();
        assert!(vide.du.is_none() && vide.suivi_mode.is_none());
    }

    #[test]
    fn creation_exige_eleve_et_periode() {
        let p = Uuid::from_u128(5);
        assert!(corps_creer_dossier(None, &p.to_string()).is_err());
        assert!(corps_creer_dossier(Some(Uuid::nil()), "").is_err());
        assert_eq!(
            corps_creer_dossier(Some(Uuid::nil()), &p.to_string())
                .unwrap()
                .periode_id,
            Some(p)
        );
    }

    #[test]
    fn horaires_saisie_controlee() {
        let mut lundi = SaisieJour {
            jour: 1,
            ..Default::default()
        };
        lundi.plages[0] = ("09:00".into(), "12:00".into());
        lundi.plages[1] = ("13:00".into(), "17:00".into());
        let mardi = SaisieJour {
            jour: 2,
            ..Default::default()
        };
        let b = corps_horaires(4, &[lundi.clone(), mardi], &[]).unwrap();
        assert_eq!(b.semaine_type.len(), 1);
        assert_eq!(
            b.semaine_type[0].plages[1],
            PlageStageDto {
                debut_min: 780,
                fin_min: 1020
            }
        );
        // Plage incomplète, inversée, chevauchée.
        let mut mauvais = lundi.clone();
        mauvais.plages[1] = ("13:00".into(), String::new());
        assert!(corps_horaires(1, &[mauvais], &[]).is_err());
        let mut inverse = lundi.clone();
        inverse.plages[0] = ("12:00".into(), "09:00".into());
        assert!(corps_horaires(1, &[inverse], &[]).is_err());
        let mut chevauche = lundi.clone();
        chevauche.plages[1] = ("11:00".into(), "15:00".into());
        assert!(corps_horaires(1, &[chevauche], &[]).is_err());
        // Exceptions : doublon, jour non travaillé, exception vide.
        let conge = SaisieException {
            jour: "2027-02-03".into(),
            non_travaille: true,
            ..Default::default()
        };
        let b = corps_horaires(1, &[], std::slice::from_ref(&conge)).unwrap();
        assert!(b.exceptions[0].plages.is_empty());
        assert!(corps_horaires(1, &[], &[conge.clone(), conge]).is_err());
        let vide = SaisieException {
            jour: "2027-02-03".into(),
            ..Default::default()
        };
        assert!(corps_horaires(1, &[], &[vide]).is_err());
    }

    #[test]
    fn resume_d_une_journee() {
        let p = [
            PlageStageDto {
                debut_min: 540,
                fin_min: 720,
            },
            PlageStageDto {
                debut_min: 780,
                fin_min: 1020,
            },
        ];
        assert_eq!(phrase_plages(&p), "09:00–12:00, 13:00–17:00 (7 h)");
        assert_eq!(phrase_plages(&[]), "Pas de stage");
        assert!(phrase_plages(&[PlageStageDto {
            debut_min: 540,
            fin_min: 600 + 30
        }])
        .contains("1 h 30"));
    }

    #[test]
    fn activites_une_par_ligne() {
        let b = corps_activites(2, " Accueil \n\n Rangement ").unwrap();
        assert_eq!(b.activites, ["Accueil", "Rangement"]);
        assert!(corps_activites(2, &"x".repeat(301)).is_err());
        assert!(corps_activites(2, &"a\n".repeat(51)).is_err());
    }

    #[test]
    fn transition_motif_borne() {
        assert!(corps_transition(1, "annule", "  ").is_err());
        assert_eq!(corps_transition(1, "a_valider", "").unwrap().motif, None);
        assert_eq!(
            corps_transition(1, "annule", " Départ ")
                .unwrap()
                .motif
                .as_deref(),
            Some("Départ")
        );
        assert!(corps_transition(1, "annule", &"x".repeat(501)).is_err());
    }
}
