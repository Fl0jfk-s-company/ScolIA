//! Logique d'écran pure de la procédure disciplinaire (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : les obligations d'engagement et de saisine, les délais, la liste « avant de pouvoir
//! décider », les droits et les transitions d'état sont calculés et décidés par le serveur (`ent-discipline`). L'écran
//! prépare les corps, borne ce que le serveur refuserait de toute façon et dit les états en mots simples.

use chrono::NaiveDate;
use ent_types::discipline_d3::{
    DecisionBody, DefenseBody, EmettrePieceBody, EngagerProcedureBody, LeverMesureBody, MesureBody,
    ObservationsBody, RemiseBody, ReponseSaisineBody, TerminerBody,
};
use uuid::Uuid;

/// Bornes du serveur (`ent-discipline::procedures::bornes`, `regles::bornes`), reprises pour prévenir avant l'envoi.
pub const FAITS_REPROCHES_MAX: usize = 4000;
pub const MOTIF_MAX: usize = 1000;

pub fn libelle_etat_procedure(code: &str) -> String {
    match code {
        "engagee" => "Engagée",
        "information_emise" => "Information préalable émise",
        "conseil_saisi" => "Conseil de discipline saisi",
        "decidee" => "Décidée",
        "notifiee" => "Décision notifiée",
        "classee" => "Classée sans sanction",
        "abandonnee" => "Abandonnée",
        "suspendue" => "Suspendue",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Ton d'un état : `ok`, `info`, `avertissement`, `mal` ou `neutre`.
pub fn ton_etat_procedure(code: &str) -> &'static str {
    match code {
        "engagee" | "information_emise" => "info",
        "conseil_saisi" | "suspendue" => "avertissement",
        "decidee" | "notifiee" => "ok",
        _ => "neutre",
    }
}

/// Une procédure terminée n'a plus de geste à proposer (le serveur refuse aussi toute transition).
pub fn est_close(etat: &str) -> bool {
    matches!(etat, "notifiee" | "classee" | "abandonnee")
}

pub fn libelle_instance(code: &str) -> String {
    match code {
        "chef" => "Chef d'établissement",
        "conseil" => "Conseil de discipline",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_motif_engagement(code: &str) -> String {
    match code {
        "a" => "Violence verbale envers un membre du personnel",
        "b" => "Acte grave envers un membre du personnel ou un autre élève",
        "c" => "Atteinte grave aux principes de la République",
        "d" => "Harcèlement ou cyberharcèlement envers un autre élève",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_motif_saisine(code: &str) -> String {
    match code {
        "violence_physique_personnel" => "Violence physique envers un membre du personnel",
        "arme" => "Arme introduite ou portée",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Pourquoi une personne reçoit la procédure : les motifs posés par le serveur ont un texte, un motif saisi reste tel quel.
pub fn libelle_raison(raison: &str) -> &str {
    match raison {
        "eleve_partie" => "Élève mis en cause",
        "autorite_parentale" => "Titulaire de l'autorité parentale",
        "choix_eleve_majeur" => "Informé à la demande de l'élève majeur",
        autre => autre,
    }
}

pub fn libelle_qualite(code: &str) -> String {
    match code {
        "eleve" => "Élève",
        "representant_legal" => "Représentant légal",
        "parent_information" => "Parent (information)",
        "personne_assistante" => "Personne qui assiste l'élève",
        "demandeur" => "Auteur de la demande de saisine",
        "membre" => "Membre du conseil de discipline",
        "temoin" => "Témoin",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Gestes de fin ou de suspension proposés selon l'état ; le serveur refuse tout geste hors de propos.
pub fn gestes_proposes(etat: &str) -> Vec<(&'static str, &'static str)> {
    match etat {
        "suspendue" => vec![("reprendre", "Reprendre la procédure")],
        e if est_close(e) || e == "decidee" => vec![],
        _ => vec![
            ("suspendre", "Suspendre"),
            ("classer", "Classer sans sanction"),
            ("abandonner", "Abandonner"),
        ],
    }
}

pub fn libelle_geste(code: &str) -> &'static str {
    match code {
        "reprendre" => "Reprendre la procédure",
        "suspendre" => "Suspendre",
        "classer" => "Classer sans sanction",
        "abandonner" => "Abandonner",
        _ => "Geste inconnu",
    }
}

/// Motif d'un geste ou d'une demande : non vide, borné.
pub fn motif_recevable(brut: &str) -> Result<String, &'static str> {
    let m = brut.trim();
    if m.is_empty() {
        return Err("Le motif est obligatoire.");
    }
    if m.chars().count() > MOTIF_MAX {
        return Err("Le motif est trop long.");
    }
    Ok(m.to_string())
}

/// Corps d'engagement : les faits reprochés sont écrits, bornés ; l'incident est celui sur lequel on s'appuie.
pub fn corps_engagement(
    eleve_id: Uuid,
    incident_ids: Vec<Uuid>,
    faits: &str,
    demande_id: Option<Uuid>,
) -> Result<EngagerProcedureBody, &'static str> {
    let f = faits.trim();
    if f.is_empty() {
        return Err("Décrivez les faits reprochés à l'élève.");
    }
    if f.chars().count() > FAITS_REPROCHES_MAX {
        return Err("Les faits reprochés sont trop longs.");
    }
    Ok(EngagerProcedureBody {
        eleve_id,
        incident_ids,
        faits_reproches: f.to_string(),
        demande_id,
    })
}

/// Corps d'un geste ; le motif est exigé pour tous (le serveur décide s'il le garde).
pub fn corps_geste(geste: &str, motif: &str) -> Result<TerminerBody, &'static str> {
    Ok(TerminerBody {
        geste: geste.to_string(),
        motif: Some(motif_recevable(motif)?),
    })
}

/// Aide à la lecture d'une obligation du serveur : `None` quand rien n'est imposé.
pub fn obligations(engagement: Option<&str>, saisine: Option<&str>) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(e) = engagement {
        v.push(format!(
            "Engagement obligatoire : {}",
            libelle_motif_engagement(e)
        ));
    }
    if let Some(s) = saisine {
        v.push(format!(
            "Conseil de discipline imposé : {}",
            libelle_motif_saisine(s)
        ));
    }
    v
}

// ─── D3b : pièces, défense, mesures, décision (listes fermées du serveur, affichées en mots simples) ───

pub const NATURES_PIECE: &[(&str, &str)] = &[
    ("information_prealable", "Information préalable"),
    ("notification_sanction", "Notification de la sanction"),
    ("classement", "Fin de procédure sans sanction"),
    ("information_parent", "Information du parent"),
    (
        "convocation_conseil",
        "Convocation devant le conseil de discipline",
    ),
];
pub const MODES_REMISE: &[(&str, &str)] = &[
    ("coffre", "Espace documents de l'ENT"),
    (
        "remise_main_propre",
        "Remise en main propre contre signature",
    ),
    ("recommande", "Lettre recommandée avec accusé de réception"),
    ("courrier_simple", "Courrier simple"),
    ("courriel", "Courriel"),
];
pub const NATURES_DEFENSE: &[(&str, &str)] = &[
    ("orale", "Observations orales (compte rendu)"),
    ("ecrite", "Observations écrites"),
    ("consultation_dossier", "Consultation du dossier"),
    ("silence", "Usage du droit de se taire"),
    ("rendez_vous_demande", "Demande de rendez-vous"),
];
pub const FONDEMENTS_MESURE: &[(&str, &str)] = &[
    ("R421-10-1", "Pendant le délai de défense (R421-10-1)"),
    ("reglement_interieur", "Règlement intérieur (privé)"),
];
pub const PORTEES_MESURE: &[(&str, &str)] = &[
    ("etablissement", "Établissement"),
    ("internat", "Internat"),
    ("demi_pension", "Demi-pension"),
];
pub const CATEGORIES_SANCTION: &[(&str, &str)] = &[
    ("avertissement", "Avertissement"),
    ("blame", "Blâme"),
    ("responsabilisation", "Mesure de responsabilisation"),
    ("exclusion_classe", "Exclusion temporaire de la classe"),
    (
        "exclusion_etablissement",
        "Exclusion temporaire de l'établissement",
    ),
    (
        "exclusion_service",
        "Exclusion temporaire d'un service annexe",
    ),
    (
        "exclusion_definitive",
        "Exclusion définitive de l'établissement",
    ),
    (
        "exclusion_definitive_service",
        "Exclusion définitive d'un service annexe",
    ),
];
pub const SERVICES_ANNEXES: &[(&str, &str)] = &[
    ("", "Aucun service"),
    ("demi_pension", "Demi-pension"),
    ("internat", "Internat"),
    ("autre", "Autre service annexe"),
];
pub const SURSIS: &[(&str, &str)] = &[
    ("aucun", "Sans sursis"),
    ("total", "Sursis total"),
    ("partiel", "Sursis partiel"),
];

/// Les options d'une liste fermée, prêtes pour une sélection.
pub fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn texte_optionnel(brut: &str) -> Option<String> {
    let t = brut.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Date saisie `AAAA-MM-JJ` ; vide : absente.
pub fn date_optionnelle(brut: &str) -> Result<Option<NaiveDate>, &'static str> {
    let t = brut.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Date invalide.")
}

/// Nombre entier optionnel (jours, heures) ; vide : absent.
pub fn nombre_optionnel(brut: &str) -> Result<Option<i16>, &'static str> {
    let t = brut.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.parse::<i16>().map(Some).map_err(|_| "Nombre invalide.")
}

pub fn corps_piece(nature: &str, mode: &str) -> Result<EmettrePieceBody, &'static str> {
    if nature.is_empty() || mode.is_empty() {
        return Err("Choisissez la pièce et son mode de remise.");
    }
    Ok(EmettrePieceBody {
        nature: nature.to_string(),
        mode: mode.to_string(),
        modes: vec![],
        proteges: vec![],
    })
}

/// Défense : ce qui est dit ou écrit est consigné tel quel ; le droit de se taire n'est jamais interprété.
pub fn corps_defense(
    nature: &str,
    texte: &str,
    presents: &str,
    copie_remise: bool,
) -> Result<DefenseBody, &'static str> {
    if nature.is_empty() {
        return Err("Choisissez la nature de la défense.");
    }
    Ok(DefenseBody {
        nature: nature.to_string(),
        texte: texte_optionnel(texte),
        presents: texte_optionnel(presents),
        copie_remise: Some(copie_remise),
        document_id: None,
        tenue_le: None,
        interprete: None,
    })
}

pub fn corps_mesure(
    fondement: &str,
    fin: &str,
    motif: &str,
    mode: &str,
    portee: &str,
) -> Result<MesureBody, &'static str> {
    if fondement.is_empty() || mode.is_empty() {
        return Err("Choisissez le fondement et le mode de remise.");
    }
    let fin = date_optionnelle(fin)?.ok_or("La date de fin de la mesure est obligatoire.")?;
    Ok(MesureBody {
        fondement: fondement.to_string(),
        fin,
        motif: motif_recevable(motif)?,
        mode: mode.to_string(),
        portee: texte_optionnel(portee),
    })
}

pub fn corps_levee(motif: &str, mode: &str) -> Result<LeverMesureBody, &'static str> {
    if mode.is_empty() {
        return Err("Choisissez le mode de remise.");
    }
    Ok(LeverMesureBody {
        motif: motif_recevable(motif)?,
        mode: mode.to_string(),
    })
}

/// Saisie de la décision (textes bruts de l'écran).
#[derive(Clone, Debug, Default)]
pub struct SaisieDecision {
    pub categorie: String,
    pub service: String,
    pub duree_jours: String,
    pub debut: String,
    pub heures: String,
    pub sursis: String,
    pub sursis_jours: String,
    pub revocable_jusqu_au: String,
    pub alternative_proposee: bool,
    pub motivation: String,
}

/// Corps de la décision : l'écran ne fait que lire les nombres et les dates ; la cohérence (durée, sursis, services,
/// plafonds, saisine imposée) est jugée par le serveur, qui motive son refus.
pub fn corps_decision(s: &SaisieDecision) -> Result<DecisionBody, &'static str> {
    if s.categorie.is_empty() {
        return Err("Choisissez la sanction.");
    }
    let motivation = s.motivation.trim();
    if motivation.is_empty() {
        return Err("La motivation de la décision est obligatoire.");
    }
    Ok(DecisionBody {
        categorie: s.categorie.clone(),
        service: texte_optionnel(&s.service),
        duree_jours: nombre_optionnel(&s.duree_jours)?,
        debut: date_optionnelle(&s.debut)?,
        heures: nombre_optionnel(&s.heures)?,
        sursis: if s.sursis.is_empty() {
            "aucun".to_string()
        } else {
            s.sursis.clone()
        },
        sursis_jours: nombre_optionnel(&s.sursis_jours)?,
        revocable_jusqu_au: date_optionnelle(&s.revocable_jusqu_au)?,
        alternative_proposee: s.alternative_proposee,
        motivation: motivation.to_string(),
    })
}

// ─── D3c : preuves de remise et demandes de saisine ───

pub const ETATS_REMISE: &[(&str, &str)] = &[
    ("presentee", "Présentée"),
    ("avisee", "Avisée"),
    ("distribuee", "Distribuée"),
    ("non_reclamee", "Non réclamée"),
    ("retournee", "Retournée"),
    (
        "refusee",
        "Refusée (refus de signer constaté par un témoin)",
    ),
];

pub fn libelle_etat_remise(code: &str) -> String {
    match code {
        "emise" => "À remettre",
        "presentee" => "Présentée",
        "avisee" => "Avisée",
        "distribuee" => "Distribuée",
        "non_reclamee" => "Non réclamée",
        "retournee" => "Retournée",
        "refusee" => "Refusée",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_nature_piece(code: &str) -> String {
    NATURES_PIECE
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| match code {
            "mesure_conservatoire" => "Mesure conservatoire".to_string(),
            "levee_mesure" => "Levée de la mesure conservatoire".to_string(),
            "refus_saisine" => "Réponse à une demande de saisine".to_string(),
            autre => autre.to_string(),
        })
}

pub fn libelle_mode_remise(code: &str) -> String {
    MODES_REMISE
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| code.to_string())
}

/// Remise : l'état est celui du fait constaté ; la date par défaut est celle du serveur (jamais supposée ici) ; le
/// numéro d'envoi est facultatif. Le serveur refuse un état incohérent avec le mode (ex. refus sans témoin).
pub fn corps_remise(etat: &str, numero_envoi: &str) -> Result<RemiseBody, &'static str> {
    if etat.is_empty() {
        return Err("Choisissez ce qui s'est passé.");
    }
    Ok(RemiseBody {
        etat: etat.to_string(),
        le: None,
        numero_envoi: texte_optionnel(numero_envoi),
        preuve_document_id: None,
        temoin_user_id: None,
    })
}

/// Réponse à une demande de saisine : saisir le conseil (procédure choisie) ou refuser avec motivation.
pub fn corps_reponse_saisine(
    procedure: &str,
    motivation: &str,
) -> Result<ReponseSaisineBody, &'static str> {
    let p = procedure.trim();
    if p.is_empty() {
        return Ok(ReponseSaisineBody {
            saisir: None,
            motivation: Some(motif_recevable(motivation)?),
        });
    }
    let id = Uuid::parse_str(p).map_err(|_| "Procédure invalide.")?;
    Ok(ReponseSaisineBody {
        saisir: Some(id),
        motivation: texte_optionnel(motivation),
    })
}

// ─── Vue de la famille et de l'élève ───

/// Ce que la famille peut déposer : des observations écrites ou une demande de rendez-vous.
pub const DEPOTS_FAMILLE: &[(&str, &str)] = &[
    ("ecrite", "Mes observations écrites"),
    ("rendez_vous_demande", "Je demande à être reçu(e)"),
];

pub fn corps_observations(nature: &str, texte: &str) -> Result<ObservationsBody, &'static str> {
    if nature.is_empty() {
        return Err("Choisissez ce que vous déposez.");
    }
    let t = texte.trim();
    if t.is_empty() {
        return Err("Écrivez votre message.");
    }
    Ok(ObservationsBody {
        nature: nature.to_string(),
        texte: t.to_string(),
    })
}

/// Lecture de la procédure par la famille, en mots simples (sans jargon de dossier).
pub fn libelle_etat_famille(code: &str) -> String {
    match code {
        "engagee" | "information_emise" => "En cours : vous pouvez présenter votre défense",
        "conseil_saisi" => "Le conseil de discipline est saisi",
        "decidee" | "notifiee" => "Décision prise",
        "classee" => "Classée : aucune sanction",
        "abandonnee" => "Abandonnée",
        "suspendue" => "Suspendue",
        autre => return autre.to_string(),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faits_obligatoires_et_bornes() {
        let e = Uuid::nil();
        assert!(corps_engagement(e, vec![], "  ", None).is_err());
        assert!(corps_engagement(e, vec![], &"x".repeat(FAITS_REPROCHES_MAX + 1), None).is_err());
        let c = corps_engagement(e, vec![e], " Bousculade. ", None).unwrap();
        assert_eq!(c.faits_reproches, "Bousculade.");
        assert_eq!(c.incident_ids, vec![e]);
    }

    #[test]
    fn gestes_selon_etat() {
        assert_eq!(gestes_proposes("suspendue").len(), 1);
        assert!(gestes_proposes("classee").is_empty());
        assert!(gestes_proposes("notifiee").is_empty());
        assert_eq!(gestes_proposes("engagee").len(), 3);
    }

    #[test]
    fn motif_obligatoire_pour_un_geste() {
        assert!(corps_geste("classer", " ").is_err());
        assert_eq!(
            corps_geste("classer", " faits non établis ")
                .unwrap()
                .motif
                .as_deref(),
            Some("faits non établis")
        );
    }

    #[test]
    fn obligations_dites_sans_les_inventer() {
        assert!(obligations(None, None).is_empty());
        assert_eq!(obligations(Some("d"), Some("arme")).len(), 2);
        assert_eq!(libelle_etat_procedure("inconnu"), "inconnu");
    }

    #[test]
    fn decision_lit_sans_juger() {
        let mut s = SaisieDecision {
            categorie: "exclusion_etablissement".into(),
            motivation: " Faits graves. ".into(),
            duree_jours: "3".into(),
            debut: "2026-12-07".into(),
            ..Default::default()
        };
        let c = corps_decision(&s).unwrap();
        assert_eq!(c.duree_jours, Some(3));
        assert_eq!(c.sursis, "aucun");
        assert_eq!(c.motivation, "Faits graves.");
        s.duree_jours = "trois".into();
        assert!(corps_decision(&s).is_err());
        s.duree_jours = String::new();
        s.motivation = " ".into();
        assert!(corps_decision(&s).is_err());
        s.motivation = "x".into();
        s.categorie = String::new();
        assert!(corps_decision(&s).is_err());
    }

    #[test]
    fn mesure_exige_une_fin_et_un_motif() {
        assert!(corps_mesure("R421-10-1", "", "m", "coffre", "").is_err());
        assert!(corps_mesure("R421-10-1", "2026-12-10", " ", "coffre", "").is_err());
        let m = corps_mesure("R421-10-1", "2026-12-10", "danger", "coffre", "").unwrap();
        assert!(m.portee.is_none());
        assert!(corps_levee("raison", "").is_err());
    }

    #[test]
    fn defense_consignee_telle_quelle() {
        let d = corps_defense("silence", "", "", false).unwrap();
        assert!(d.texte.is_none());
        assert!(corps_defense("", "x", "", false).is_err());
        assert!(corps_piece("", "coffre").is_err());
        assert!(date_optionnelle("31/12").is_err());
    }

    #[test]
    fn remise_et_saisine() {
        assert!(corps_remise("", "").is_err());
        let r = corps_remise("distribuee", " AR123 ").unwrap();
        assert_eq!(r.numero_envoi.as_deref(), Some("AR123"));
        assert!(r.le.is_none());
        assert!(corps_reponse_saisine("", "").is_err());
        assert!(corps_reponse_saisine("", "faits mineurs")
            .unwrap()
            .saisir
            .is_none());
        assert!(corps_reponse_saisine("pas-un-uuid", "").is_err());
        let p = Uuid::nil().to_string();
        assert_eq!(
            corps_reponse_saisine(&p, "").unwrap().saisir,
            Some(Uuid::nil())
        );
        assert_eq!(libelle_etat_remise("emise"), "À remettre");
        assert_eq!(
            libelle_nature_piece("levee_mesure"),
            "Levée de la mesure conservatoire"
        );
    }

    #[test]
    fn depot_famille() {
        assert!(corps_observations("", "x").is_err());
        assert!(corps_observations("ecrite", "  ").is_err());
        assert_eq!(
            corps_observations("ecrite", " bonjour ").unwrap().texte,
            "bonjour"
        );
        assert!(libelle_etat_famille("classee").contains("aucune sanction"));
    }
}
