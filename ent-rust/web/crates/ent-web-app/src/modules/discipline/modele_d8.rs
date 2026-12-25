//! Logique d'écran pure du suivi éducatif et de la commission éducative (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : les droits (`discipline.suivi.gerer`, `discipline.commission.gerer`, équipe d'un suivi),
//! la confidentialité des entrées, le contrôle des textes destinés à la famille, les délais et les refus sont décidés
//! par le serveur. L'écran prépare les corps, dit les états en mots simples et refuse seulement ce que le serveur
//! refuserait de toute façon (champ vide, date invalide, code hors liste).

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use ent_types::discipline_d8::{
    BilanBody, CasBody, EntreeBody, ExamenBody, FinMembreBody, GesteMesureBody, InscriptionBody,
    MembreCommissionBody, MesureBody, MesureProposeeBody, MesureTypeBody, OuvrirSuiviBody,
    SaisineBody, SeanceCommissionBody, SignatureBody,
};
use uuid::Uuid;

use crate::noyau::temps::paris_vers_utc;

pub const MOTIFS_SUIVI: &[(&str, &str)] = &[
    ("comportement", "Comportement"),
    ("decrochage", "Décrochage"),
    ("relations", "Relations avec les autres"),
    ("travail", "Travail scolaire"),
    ("reintegration", "Retour après une exclusion"),
    ("autre", "Autre"),
];

pub const NATURES_ENTREE: &[(&str, &str)] = &[
    ("entretien", "Entretien"),
    ("observation", "Observation"),
    ("point", "Point d'étape"),
    ("engagement", "Engagement"),
];

pub const VISIBILITES: &[(&str, &str)] = &[
    ("cpe", "Auteur et CPE"),
    ("equipe", "Équipe du suivi"),
    ("famille", "Équipe et famille"),
];

pub const NATURES_MESURE: &[(&str, &str)] = &[
    ("prevention", "Mesure de prévention"),
    ("accompagnement", "Mesure d'accompagnement"),
    ("reparation", "Mesure de réparation"),
];

pub const QUALITES_COMMISSION: &[(&str, &str)] = &[
    (
        "president",
        "Président (chef d'établissement ou son représentant)",
    ),
    ("cpe", "Conseiller principal d'éducation"),
    ("professeur", "Professeur"),
    ("parent", "Représentant des parents"),
    ("autre", "Autre membre"),
];

pub const MOTIFS_COMMISSION: &[(&str, &str)] = &[
    ("comportement", "Comportement répété"),
    ("integration", "Difficulté d'intégration"),
    ("absenteisme", "Absentéisme"),
    ("prealable_procedure", "Avant une éventuelle procédure"),
    ("suivi_mesures", "Suivi de mesures"),
    ("autre", "Autre"),
];

pub const SIGNATAIRES: &[(&str, &str)] = &[
    ("eleve", "L'élève"),
    ("representant", "Un représentant légal"),
];

/// Motifs tracés de la lecture d'un texte confidentiel par la direction (R-DS22).
pub const MOTIFS_LECTURE: &[(&str, &str)] = &[
    ("protection_eleve", "Protection de l'élève"),
    (
        "continuite_suivi",
        "Continuité du suivi (CPE absente ou partie)",
    ),
    ("contentieux", "Contentieux ou recours"),
];

fn trouver(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

pub fn libelle_motif_suivi(code: &str) -> String {
    trouver(MOTIFS_SUIVI, code)
}

/// Vue famille : le serveur envoie le **libellé** de la nature (« Engagement »), pas son code.
pub fn est_engagement_famille(nature: &str) -> bool {
    nature == libelle_nature_entree("engagement")
}

pub fn libelle_nature_entree(code: &str) -> String {
    match code {
        "bilan" => "Bilan".to_string(),
        autre => trouver(NATURES_ENTREE, autre),
    }
}

pub fn libelle_visibilite(code: &str) -> String {
    trouver(VISIBILITES, code)
}

pub fn libelle_nature_mesure(code: &str) -> String {
    trouver(NATURES_MESURE, code)
}

pub fn libelle_qualite(code: &str) -> String {
    trouver(QUALITES_COMMISSION, code)
}

pub fn libelle_motif_commission(code: &str) -> String {
    trouver(MOTIFS_COMMISSION, code)
}

pub fn libelle_etat_suivi(code: &str) -> String {
    match code {
        "ouvert" => "Ouvert",
        "clos" => "Clos",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_etat_mesure(code: &str) -> String {
    match code {
        "prevue" => "Prévue",
        "en_cours" => "En cours",
        "realisee" => "Réalisée",
        "abandonnee" => "Abandonnée",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Ton d'un état : `ok`, `info`, `avertissement` ou `neutre`.
pub fn ton_etat_mesure(code: &str) -> &'static str {
    match code {
        "realisee" => "ok",
        "en_cours" => "info",
        "prevue" => "avertissement",
        _ => "neutre",
    }
}

pub fn libelle_etat_cas(code: &str) -> String {
    match code {
        "propose" => "Proposé",
        "saisi" => "Saisi",
        "inscrit" => "Inscrit à une séance",
        "examine" => "Examiné",
        "refuse" => "Saisine refusée",
        "retire" => "Retiré",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn ton_etat_cas(code: &str) -> &'static str {
    match code {
        "examine" => "ok",
        "inscrit" | "saisi" => "info",
        "propose" => "avertissement",
        _ => "neutre",
    }
}

pub fn libelle_etat_seance(code: &str) -> String {
    match code {
        "planifiee" => "Planifiée",
        "tenue" => "Tenue",
        "annulee" => "Annulée",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Gestes d'une mesure éducative à un état donné (le serveur refuse les autres).
pub fn gestes_mesure(etat: &str) -> Vec<(&'static str, &'static str)> {
    match etat {
        "prevue" => vec![("demarrer", "Démarrer"), ("abandonner", "Abandonner")],
        "en_cours" => vec![
            ("realiser", "Marquer réalisée"),
            ("abandonner", "Abandonner"),
        ],
        _ => vec![],
    }
}

/// Jours avant l'échéance (négatif : dépassée).
pub fn jours_avant(echeance: NaiveDate, aujourdhui: NaiveDate) -> i64 {
    (echeance - aujourdhui).num_days()
}

/// « Bilan dans 3 jours », « Bilan aujourd'hui », « Bilan en retard de 2 jours ».
pub fn libelle_echeance(echeance: NaiveDate, aujourdhui: NaiveDate) -> String {
    match jours_avant(echeance, aujourdhui) {
        0 => "Bilan aujourd'hui".to_string(),
        1 => "Bilan demain".to_string(),
        n if n > 1 => format!("Bilan dans {n} jours"),
        -1 => "Bilan en retard d'un jour".to_string(),
        n => format!("Bilan en retard de {} jours", -n),
    }
}

/// Une entrée d'engagement attend sa signature tant qu'un des deux signataires n'a pas signé.
pub fn signature_attendue(nature: &str, eleve: Option<NaiveDate>, repr: Option<NaiveDate>) -> bool {
    nature == "engagement" && (eleve.is_none() || repr.is_none())
}

/// Signataires encore à recueillir pour un engagement.
pub fn signataires_restants(
    eleve: Option<NaiveDate>,
    repr: Option<NaiveDate>,
) -> Vec<(&'static str, &'static str)> {
    SIGNATAIRES
        .iter()
        .filter(|(c, _)| match *c {
            "eleve" => eleve.is_none(),
            _ => repr.is_none(),
        })
        .copied()
        .collect()
}

fn texte(brut: &str) -> Option<String> {
    let t = brut.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn texte_requis(brut: &str, message: &str) -> Result<String, String> {
    texte(brut).ok_or_else(|| message.to_string())
}

fn date_requise(brut: &str, nom: &str) -> Result<NaiveDate, String> {
    let t = brut.trim();
    if t.is_empty() {
        return Err(format!("{nom} : date obligatoire."));
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d").map_err(|_| format!("{nom} : date invalide."))
}

fn date_facultative(brut: &str, nom: &str) -> Result<Option<NaiveDate>, String> {
    if brut.trim().is_empty() {
        Ok(None)
    } else {
        date_requise(brut, nom).map(Some)
    }
}

fn dans(liste: &[(&str, &str)], code: &str, message: &str) -> Result<String, String> {
    liste
        .iter()
        .any(|(c, _)| *c == code)
        .then(|| code.to_string())
        .ok_or_else(|| message.to_string())
}

/// Champs saisis à l'ouverture d'un suivi.
#[derive(Debug, Clone, Default)]
pub struct SaisieSuivi {
    pub motif: String,
    pub objectifs: String,
    pub bilan_prevu: String,
}

pub fn corps_ouvrir_suivi(
    eleve: Option<Uuid>,
    referent: Option<Uuid>,
    equipe: &[Uuid],
    s: &SaisieSuivi,
    aujourdhui: NaiveDate,
) -> Result<OuvrirSuiviBody, String> {
    let eleve = eleve.ok_or("Choisissez l'élève.")?;
    let referent = referent.ok_or("Choisissez le référent du suivi.")?;
    let motif = dans(MOTIFS_SUIVI, &s.motif, "Choisissez le motif du suivi.")?;
    let objectifs = texte_requis(&s.objectifs, "Les objectifs du suivi sont obligatoires.")?;
    let bilan = date_requise(&s.bilan_prevu, "Bilan prévu")?;
    if bilan <= aujourdhui {
        return Err("Le bilan doit être prévu après aujourd'hui.".to_string());
    }
    let mut equipe: Vec<Uuid> = equipe.iter().copied().filter(|u| *u != referent).collect();
    equipe.dedup();
    Ok(OuvrirSuiviBody {
        eleve_id: eleve,
        motif,
        objectifs,
        referent_user_id: referent,
        bilan_prevu_le: bilan,
        equipe,
    })
}

pub fn corps_entree(
    nature: &str,
    tenue_le: &str,
    visibilite: &str,
    contenu: &str,
    presents: &str,
) -> Result<EntreeBody, String> {
    Ok(EntreeBody {
        nature: dans(NATURES_ENTREE, nature, "Choisissez la nature de l'entrée.")?,
        tenue_le: date_requise(tenue_le, "Date")?,
        visibilite: dans(
            VISIBILITES,
            visibilite,
            "Choisissez qui peut lire l'entrée.",
        )?,
        texte: texte_requis(contenu, "Le texte de l'entrée est obligatoire.")?,
        presents: texte(presents),
    })
}

pub fn corps_signature(signataire: &str, le: &str) -> Result<SignatureBody, String> {
    Ok(SignatureBody {
        signataire: dans(SIGNATAIRES, signataire, "Choisissez qui signe.")?,
        le: date_requise(le, "Date de signature")?,
    })
}

pub fn corps_bilan(bilan: &str) -> Result<BilanBody, String> {
    Ok(BilanBody {
        bilan: texte_requis(bilan, "Le bilan est obligatoire pour clore le suivi.")?,
    })
}

pub fn motif_requis(motif: &str) -> Result<String, String> {
    texte_requis(motif, "Le motif est obligatoire.")
}

pub fn corps_type_mesure(
    nature: &str,
    libelle: &str,
    ordre: &str,
) -> Result<MesureTypeBody, String> {
    let ordre = match ordre.trim() {
        "" => 0,
        t => t.parse::<i16>().map_err(|_| "Ordre : nombre invalide.")?,
    };
    Ok(MesureTypeBody {
        nature: dans(NATURES_MESURE, nature, "Choisissez la nature de la mesure.")?,
        libelle: texte_requis(libelle, "Le libellé est obligatoire.")?,
        ordre,
    })
}

/// Champs saisis d'une mesure éducative (prévue depuis un suivi : origine et élève viennent du suivi).
#[derive(Debug, Clone, Default)]
pub struct SaisieMesure {
    pub type_id: String,
    pub precision: String,
    pub debut: String,
    pub echeance: String,
}

pub fn corps_mesure(
    eleve: Uuid,
    origine: &str,
    origine_id: Uuid,
    responsable: Option<Uuid>,
    s: &SaisieMesure,
) -> Result<MesureBody, String> {
    let type_id = Uuid::parse_str(s.type_id.trim()).map_err(|_| "Choisissez le type de mesure.")?;
    let responsable = responsable.ok_or("Choisissez le responsable de la mesure.")?;
    let (debut, echeance) = (
        date_requise(&s.debut, "Début")?,
        date_requise(&s.echeance, "Échéance du bilan")?,
    );
    if echeance < debut {
        return Err("Le bilan ne peut pas précéder le début.".to_string());
    }
    Ok(MesureBody {
        eleve_id: eleve,
        type_id,
        origine: origine.to_string(),
        origine_id,
        precision: texte(&s.precision),
        responsable_user_id: responsable,
        debut,
        echeance_bilan: echeance,
    })
}

pub fn corps_geste_mesure(geste: &str, contenu: &str) -> Result<GesteMesureBody, String> {
    match geste {
        "demarrer" => Ok(GesteMesureBody {
            geste: geste.to_string(),
            texte: None,
        }),
        "realiser" => Ok(GesteMesureBody {
            geste: geste.to_string(),
            texte: Some(texte_requis(
                contenu,
                "Le bilan de la mesure est obligatoire.",
            )?),
        }),
        "abandonner" => Ok(GesteMesureBody {
            geste: geste.to_string(),
            texte: Some(texte_requis(
                contenu,
                "Le motif de l'abandon est obligatoire.",
            )?),
        }),
        _ => Err("Choisissez le geste.".to_string()),
    }
}

pub fn corps_membre_commission(
    user: Option<Uuid>,
    qualite: &str,
    debut: &str,
) -> Result<MembreCommissionBody, String> {
    Ok(MembreCommissionBody {
        user_id: user.ok_or("Choisissez la personne.")?,
        qualite: dans(
            QUALITES_COMMISSION,
            qualite,
            "Choisissez la qualité du membre.",
        )?,
        debut: date_facultative(debut, "Début")?,
    })
}

pub fn corps_fin_membre(fin: &str, motif: &str) -> Result<FinMembreBody, String> {
    Ok(FinMembreBody {
        fin: date_requise(fin, "Fin")?,
        motif: motif_requis(motif)?,
    })
}

pub fn corps_cas(eleve: Option<Uuid>, motif: &str, expose: &str) -> Result<CasBody, String> {
    Ok(CasBody {
        eleve_id: eleve.ok_or("Choisissez l'élève.")?,
        motif: dans(
            MOTIFS_COMMISSION,
            motif,
            "Choisissez le motif de la saisine.",
        )?,
        expose: texte_requis(expose, "L'exposé de la situation est obligatoire.")?,
    })
}

/// Saisine de la direction : accepter, ou refuser avec un motif.
pub fn corps_saisine(accepter: bool, motif: &str) -> Result<SaisineBody, String> {
    if !accepter && texte(motif).is_none() {
        return Err("Le motif du refus est obligatoire.".to_string());
    }
    Ok(SaisineBody {
        accepter,
        motif: if accepter { None } else { texte(motif) },
    })
}

/// Mesure saisie à l'examen d'un cas.
#[derive(Debug, Clone)]
pub struct SaisieMesureProposee {
    pub type_id: String,
    pub responsable: Option<Uuid>,
    pub debut: String,
    pub echeance: String,
    pub precision: String,
}

pub fn corps_mesure_proposee(s: &SaisieMesureProposee) -> Result<MesureProposeeBody, String> {
    let m = corps_mesure(
        Uuid::nil(),
        "commission",
        Uuid::nil(),
        s.responsable,
        &SaisieMesure {
            type_id: s.type_id.clone(),
            precision: s.precision.clone(),
            debut: s.debut.clone(),
            echeance: s.echeance.clone(),
        },
    )?;
    Ok(MesureProposeeBody {
        type_id: m.type_id,
        responsable_user_id: m.responsable_user_id,
        debut: m.debut,
        echeance_bilan: m.echeance_bilan,
        precision: m.precision,
    })
}

pub fn corps_examen(
    presents: &str,
    propositions: &str,
    compte_rendu: &str,
    mesures: Vec<MesureProposeeBody>,
) -> Result<ExamenBody, String> {
    Ok(ExamenBody {
        presents: texte(presents),
        propositions: texte(propositions),
        compte_rendu: texte_requis(compte_rendu, "Le compte rendu est obligatoire.")?,
        mesures,
    })
}

fn instant(jour: &str, heure: &str, nom: &str) -> Result<DateTime<Utc>, String> {
    let j = date_requise(jour, nom)?;
    let t = heure.trim();
    let h = NaiveTime::parse_from_str(t, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M:%S"))
        .map_err(|_| format!("{nom} : heure invalide."))?;
    Ok(paris_vers_utc(NaiveDateTime::new(j, h)))
}

pub fn corps_seance_commission(
    jour: &str,
    heure: &str,
    lieu: &str,
    president: Option<Uuid>,
) -> Result<SeanceCommissionBody, String> {
    Ok(SeanceCommissionBody {
        debut: instant(jour, heure, "Séance")?,
        lieu: texte_requis(lieu, "Le lieu est obligatoire.")?,
        president_user_id: president.ok_or("Choisissez le président de séance.")?,
    })
}

pub fn corps_inscription(cas: &str, jour: &str, heure: &str) -> Result<InscriptionBody, String> {
    Ok(InscriptionBody {
        cas_id: Uuid::parse_str(cas.trim()).map_err(|_| "Choisissez le cas à inscrire.")?,
        horaire: instant(jour, heure, "Horaire de la famille")?,
    })
}

/// Équipe et clôture d'un suivi : qui gère les suivis, ou son référent.
pub fn peut_conduire(gere: bool, referent: bool) -> bool {
    gere || referent
}

/// Agir sur une mesure : son responsable, ou qui gère les suivis ou la commission.
pub fn peut_agir_mesure(responsable: bool, gere_suivi: bool, gere_commission: bool) -> bool {
    responsable || gere_suivi || gere_commission
}

/// Visibilités proposées : « Auteur et CPE » seulement à un CPE (refusée aux autres).
pub fn visibilites_pour(cpe: bool) -> Vec<(&'static str, &'static str)> {
    VISIBILITES
        .iter()
        .filter(|(c, _)| cpe || *c != "cpe")
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn droits_du_suivi() {
        assert!(peut_conduire(true, false) && peut_conduire(false, true));
        assert!(!peut_conduire(false, false));
        assert!(peut_agir_mesure(false, false, true));
        assert!(!peut_agir_mesure(false, false, false));
        assert!(visibilites_pour(true).iter().any(|(c, _)| *c == "cpe"));
        assert!(!visibilites_pour(false).iter().any(|(c, _)| *c == "cpe"));
        assert_eq!(visibilites_pour(false).len(), VISIBILITES.len() - 1);
    }

    use super::*;

    fn d(j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, j).unwrap()
    }

    #[test]
    fn libelles_en_mots_et_codes_inconnus_conserves() {
        assert_eq!(libelle_motif_suivi("decrochage"), "Décrochage");
        assert_eq!(libelle_motif_suivi("zzz"), "zzz");
        assert_eq!(libelle_nature_entree("bilan"), "Bilan");
        assert_eq!(libelle_visibilite("famille"), "Équipe et famille");
        assert_eq!(libelle_etat_cas("inscrit"), "Inscrit à une séance");
        assert_eq!(ton_etat_cas("propose"), "avertissement");
        assert_eq!(ton_etat_mesure("realisee"), "ok");
        assert_eq!(libelle_etat_seance("tenue"), "Tenue");
    }

    #[test]
    fn echeance_dite_en_mots() {
        assert_eq!(libelle_echeance(d(10), d(10)), "Bilan aujourd'hui");
        assert_eq!(libelle_echeance(d(11), d(10)), "Bilan demain");
        assert_eq!(libelle_echeance(d(15), d(10)), "Bilan dans 5 jours");
        assert_eq!(libelle_echeance(d(9), d(10)), "Bilan en retard d'un jour");
        assert_eq!(libelle_echeance(d(7), d(10)), "Bilan en retard de 3 jours");
    }

    #[test]
    fn gestes_selon_l_etat() {
        let codes = |e| {
            gestes_mesure(e)
                .into_iter()
                .map(|(c, _)| c)
                .collect::<Vec<_>>()
        };
        assert_eq!(codes("prevue"), ["demarrer", "abandonner"]);
        assert_eq!(codes("en_cours"), ["realiser", "abandonner"]);
        assert!(codes("realisee").is_empty());
    }

    #[test]
    fn signatures_restantes_d_un_engagement() {
        assert!(signature_attendue("engagement", None, Some(d(1))));
        assert!(!signature_attendue("engagement", Some(d(1)), Some(d(1))));
        assert!(!signature_attendue("entretien", None, None));
        let restants = signataires_restants(Some(d(1)), None);
        assert_eq!(restants.len(), 1);
        assert_eq!(restants[0].0, "representant");
    }

    #[test]
    fn ouverture_de_suivi_validee() {
        let (e, r, a) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let mut s = SaisieSuivi {
            motif: "travail".into(),
            objectifs: " Retrouver de la régularité ".into(),
            bilan_prevu: "2026-12-20".into(),
        };
        let b = corps_ouvrir_suivi(Some(e), Some(r), &[a, r], &s, d(6)).unwrap();
        assert_eq!(
            b.equipe,
            vec![a],
            "le référent n'est pas répété dans l'équipe"
        );
        assert_eq!(b.objectifs, "Retrouver de la régularité");
        assert!(corps_ouvrir_suivi(None, Some(r), &[], &s, d(6)).is_err());
        assert!(corps_ouvrir_suivi(Some(e), None, &[], &s, d(6)).is_err());
        s.bilan_prevu = "2026-12-06".into();
        assert!(corps_ouvrir_suivi(Some(e), Some(r), &[], &s, d(6)).is_err());
        s.bilan_prevu = "2026-12-20".into();
        s.motif = "libre".into();
        assert!(corps_ouvrir_suivi(Some(e), Some(r), &[], &s, d(6)).is_err());
        s.motif = "travail".into();
        s.objectifs = "  ".into();
        assert!(corps_ouvrir_suivi(Some(e), Some(r), &[], &s, d(6)).is_err());
    }

    #[test]
    fn entree_signature_et_bilan() {
        let b = corps_entree("entretien", "2026-12-08", "equipe", " Échange calme ", " ").unwrap();
        assert_eq!((b.texte.as_str(), b.presents), ("Échange calme", None));
        assert!(corps_entree("bilan", "2026-12-08", "equipe", "x", "").is_err());
        assert!(corps_entree("entretien", "2026-12-08", "tous", "x", "").is_err());
        assert!(corps_entree("entretien", "", "equipe", "x", "").is_err());
        assert!(corps_entree("entretien", "2026-12-08", "equipe", " ", "").is_err());
        assert!(corps_signature("eleve", "2026-12-08").is_ok());
        assert!(corps_signature("parent", "2026-12-08").is_err());
        assert!(corps_bilan("  ").is_err());
        assert_eq!(corps_bilan(" Bon ").unwrap().bilan, "Bon");
        assert!(motif_requis(" ").is_err());
    }

    #[test]
    fn mesure_et_gestes() {
        let (e, o, r) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let mut s = SaisieMesure {
            type_id: Uuid::from_u128(9).to_string(),
            precision: " ".into(),
            debut: "2026-12-08".into(),
            echeance: "2026-12-20".into(),
        };
        let m = corps_mesure(e, "suivi", o, Some(r), &s).unwrap();
        assert_eq!((m.origine.as_str(), m.precision), ("suivi", None));
        assert!(corps_mesure(e, "suivi", o, None, &s).is_err());
        s.echeance = "2026-12-01".into();
        assert!(corps_mesure(e, "suivi", o, Some(r), &s).is_err());
        s.echeance = "2026-12-20".into();
        s.type_id = "".into();
        assert!(corps_mesure(e, "suivi", o, Some(r), &s).is_err());
        assert!(corps_geste_mesure("demarrer", "").unwrap().texte.is_none());
        assert!(corps_geste_mesure("realiser", " ").is_err());
        assert!(corps_geste_mesure("abandonner", "Départ").is_ok());
        assert!(corps_geste_mesure("effacer", "x").is_err());
        assert!(corps_type_mesure("prevention", "Tutorat", "").is_ok());
        assert!(corps_type_mesure("amende", "x", "").is_err());
        assert!(corps_type_mesure("prevention", "x", "abc").is_err());
    }

    #[test]
    fn commission_membres_cas_et_saisine() {
        let u = Uuid::from_u128(1);
        assert!(corps_membre_commission(Some(u), "cpe", "")
            .unwrap()
            .debut
            .is_none());
        assert!(corps_membre_commission(None, "cpe", "").is_err());
        assert!(corps_membre_commission(Some(u), "chef", "").is_err());
        assert!(corps_membre_commission(Some(u), "cpe", "2026-13-01").is_err());
        assert!(corps_fin_membre("2026-12-20", "").is_err());
        assert!(corps_fin_membre("2026-12-20", "Départ").is_ok());
        assert!(corps_cas(Some(u), "absenteisme", "Absences répétées").is_ok());
        assert!(corps_cas(Some(u), "absenteisme", " ").is_err());
        assert!(corps_cas(None, "absenteisme", "x").is_err());
        assert!(corps_saisine(true, "").unwrap().motif.is_none());
        assert!(corps_saisine(false, " ").is_err());
        assert_eq!(
            corps_saisine(false, "Hors champ").unwrap().motif.as_deref(),
            Some("Hors champ")
        );
    }

    #[test]
    fn examen_et_seance() {
        assert!(corps_examen("", "", " ", vec![]).is_err());
        let e = corps_examen(" Mme X ", "", "Compte rendu", vec![]).unwrap();
        assert_eq!(
            (e.presents.as_deref(), e.propositions),
            (Some("Mme X"), None)
        );
        let s = SaisieMesureProposee {
            type_id: Uuid::from_u128(9).to_string(),
            responsable: Some(Uuid::from_u128(1)),
            debut: "2026-12-10".into(),
            echeance: "2026-12-20".into(),
            precision: "".into(),
        };
        assert!(corps_mesure_proposee(&s).is_ok());
        assert!(corps_mesure_proposee(&SaisieMesureProposee {
            responsable: None,
            ..s
        })
        .is_err());
        let b = corps_seance_commission(
            "2026-12-10",
            "14:00",
            "Salle des profs",
            Some(Uuid::from_u128(1)),
        )
        .unwrap();
        // 14 h à Paris en décembre : 13 h UTC.
        assert_eq!(b.debut.format("%H:%M").to_string(), "13:00");
        assert!(corps_seance_commission("2026-12-10", "25:00", "x", Some(Uuid::nil())).is_err());
        assert!(corps_seance_commission("2026-12-10", "14:00", " ", Some(Uuid::nil())).is_err());
        assert!(corps_seance_commission("2026-12-10", "14:00", "x", None).is_err());
        let i = corps_inscription(&Uuid::from_u128(5).to_string(), "2026-12-10", "17:30").unwrap();
        assert_eq!(i.horaire.format("%H:%M").to_string(), "16:30");
        assert!(corps_inscription("xx", "2026-12-10", "17:30").is_err());
    }

    #[test]
    fn un_engagement_de_la_vue_famille_se_reconnait_au_libelle() {
        assert!(est_engagement_famille("Engagement"));
        assert!(!est_engagement_famille("engagement"));
        assert!(!est_engagement_famille("Entretien"));
    }
}
