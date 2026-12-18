//! Logique d'écran pure des enseignements suivis par un élève (sans Leptos ni réseau), testée en natif. Le serveur décide
//! de tout (périmètre, règles de choix, capacité, admission) ; ces fonctions préparent libellés et saisies.

use chrono::NaiveDate;
use ent_types::structure_enseignements::{
    AjoutEnseignementDto, DecisionEnseignementDto, EnseignementEleveDto,
    IncoherenceEnseignementDto, ModificationEnseignementsDto, SortieEnseignementDto,
    ViolationChoixDto,
};
use ent_types::structure_offre::OffreDto;
use ent_web_ui::TonEtat;
use std::collections::HashMap;
use uuid::Uuid;

pub type ErreurChamp = (&'static str, String);

/// Natures de fin qu'un acteur peut poser à la main (`FINS_MANUELLES`) ; `fermeture_offre` est réservée à la fermeture de
/// l'offre. Les cinq valeurs se lisent dans [`libelle_fin`].
pub const FINS_MANUELLES: [(&str, &str); 4] = [
    ("changement_en_cours_annee", "Changement en cours d'année"),
    ("abandon_fin_premiere", "Abandon en fin de première"),
    ("depart", "Départ de l'élève"),
    ("correction", "Correction d'une erreur de saisie"),
];

/// Avis possibles (`AVIS`).
pub const AVIS: [(&str, &str); 3] = [
    ("favorable", "Favorable"),
    ("defavorable", "Défavorable"),
    ("reserve", "Réservé"),
];

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "choisi" => "En attente de décision",
        "accepte" => "Suivi",
        "refuse" => "Refusé",
        "retire" => "Retiré",
        "quitte" => "Quitté",
        _ => "État inconnu",
    }
}

pub fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "accepte" => TonEtat::Ok,
        "choisi" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_fin(fin: &str) -> &'static str {
    match fin {
        "fermeture_offre" => "Offre fermée",
        autre => FINS_MANUELLES
            .iter()
            .find(|(c, _)| *c == autre)
            .map(|(_, l)| *l)
            .unwrap_or("Nature de fin inconnue"),
    }
}

pub fn libelle_avis(avis: &str) -> &'static str {
    AVIS.iter()
        .find(|(c, _)| *c == avis)
        .map(|(_, l)| *l)
        .unwrap_or("Avis inconnu")
}

pub fn libelle_source(source: &str) -> &'static str {
    match source {
        "saisie" => "Saisie par l'établissement",
        "reprise_option" => "Reprise des options",
        "famille" => "Demande de la famille",
        "inscription" => "Inscription",
        _ => "Source inconnue",
    }
}

pub fn date_courte(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « depuis le 01/09/2026 », « du 01/09/2026 au 31/01/2027 », « choisi le … » tant qu'il n'a pas commencé.
pub fn libelle_dates(e: &EnseignementEleveDto) -> String {
    match (e.debut_le, e.quitte_le) {
        (Some(d), Some(q)) => format!("du {} au {}", date_courte(d), date_courte(q)),
        (Some(d), None) => format!("depuis le {}", date_courte(d)),
        (None, _) => format!("choisi le {}", date_courte(e.choisi_le)),
    }
}

/// Détail d'un enseignement quitté : nature de la fin, puis le motif s'il est communiqué.
pub fn libelle_sortie(e: &EnseignementEleveDto) -> Option<String> {
    let fin = e.fin_nature.as_deref()?;
    Some(match e.motif.as_deref().filter(|m| !m.trim().is_empty()) {
        Some(m) => format!("{} : {m}", libelle_fin(fin)),
        None => libelle_fin(fin).to_string(),
    })
}

/// En attente d'une décision d'admission.
pub fn en_attente(e: &EnseignementEleveDto) -> bool {
    e.etat == "choisi"
}

/// Peut être quitté : suivi et pas déjà quitté.
pub fn quittable(e: &EnseignementEleveDto) -> bool {
    e.etat == "accepte" && e.quitte_le.is_none()
}

/// Tri : en attente, suivis, puis l'historique ; par code d'offre ensuite.
pub fn trier(mut v: Vec<EnseignementEleveDto>) -> Vec<EnseignementEleveDto> {
    let rang = |e: &EnseignementEleveDto| match e.etat.as_str() {
        "choisi" => 0,
        "accepte" => 1,
        _ => 2,
    };
    v.sort_by(|a, b| {
        rang(a).cmp(&rang(b)).then_with(|| {
            a.offre_code
                .to_uppercase()
                .cmp(&b.offre_code.to_uppercase())
        })
    });
    v
}

pub fn resume_enseignements(v: &[EnseignementEleveDto]) -> String {
    let suivis = v.iter().filter(|e| e.etat == "accepte").count();
    let attente = v.iter().filter(|e| en_attente(e)).count();
    let pluriel = |n: usize| if n > 1 { "s" } else { "" };
    match (v.len(), suivis, attente) {
        (0, _, _) => "Aucun enseignement.".to_string(),
        (_, s, 0) => format!("{s} enseignement{} suivi{}.", pluriel(s), pluriel(s)),
        (_, s, a) => format!(
            "{s} enseignement{} suivi{}, {a} en attente de décision.",
            pluriel(s),
            pluriel(s)
        ),
    }
}

/// Offres qu'on peut proposer à l'ajout : ouvertes, pas déjà suivies ni en attente, triées par ordre puis code.
pub fn offres_ajoutables(offres: &[OffreDto], deja: &[EnseignementEleveDto]) -> Vec<OffreDto> {
    let pris: Vec<Uuid> = deja
        .iter()
        .filter(|e| e.etat == "choisi" || e.etat == "accepte")
        .map(|e| e.offre_id)
        .collect();
    let mut v: Vec<OffreDto> = offres
        .iter()
        .filter(|o| o.ferme_le.is_none() && !pris.contains(&o.id))
        .cloned()
        .collect();
    v.sort_by(|a, b| {
        a.ordre
            .cmp(&b.ordre)
            .then_with(|| a.code.to_uppercase().cmp(&b.code.to_uppercase()))
    });
    v
}

/// Options d'une liste déroulante : (identifiant, « CODE — libellé »).
pub fn options_offres(offres: &[OffreDto]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir un enseignement".to_string())];
    v.extend(
        offres
            .iter()
            .map(|o| (o.id.to_string(), format!("{} — {}", o.code, o.libelle))),
    );
    v
}

fn lire_date(s: &str, champ: &'static str) -> Result<Option<NaiveDate>, ErreurChamp> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| (champ, "La date n'est pas valide.".to_string()))
}

/// Ajout d'un enseignement : l'offre est obligatoire, la date d'effet facultative. `apercu` : rien n'est écrit.
pub fn composer_ajout(
    annee_id: Uuid,
    offre: &str,
    effet: &str,
    forcer_capacite: bool,
    apercu: bool,
) -> Result<ModificationEnseignementsDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    let offre_id = offre.parse::<Uuid>().ok();
    if offre_id.is_none() {
        erreurs.push(("ea-offre", "Choisissez un enseignement.".to_string()));
    }
    let effet = lire_date(effet, "ea-effet").unwrap_or_else(|e| {
        erreurs.push(e);
        None
    });
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(ModificationEnseignementsDto {
        annee_id,
        ajouter: vec![AjoutEnseignementDto {
            offre_id: offre_id.expect("vérifié"),
            forcer_capacite,
        }],
        quitter: Vec::new(),
        effet,
        exiger_complet: false,
        apercu,
    })
}

/// Sortie d'un enseignement : nature de fin et motif obligatoires, date d'effet (dernier jour suivi) facultative et
/// jamais antérieure au début de l'enseignement.
pub fn composer_sortie(
    e: &EnseignementEleveDto,
    fin_nature: &str,
    motif: &str,
    effet: &str,
    apercu: bool,
) -> Result<ModificationEnseignementsDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    if !FINS_MANUELLES.iter().any(|(c, _)| *c == fin_nature) {
        erreurs.push(("sq-fin", "Choisissez la nature de la sortie.".to_string()));
    }
    let m = motif.trim();
    if m.is_empty() {
        erreurs.push(("sq-motif", "Le motif est obligatoire.".to_string()));
    } else if m.chars().count() > 300 {
        erreurs.push((
            "sq-motif",
            "Le motif est limité à 300 caractères.".to_string(),
        ));
    }
    let effet = lire_date(effet, "sq-effet").unwrap_or_else(|x| {
        erreurs.push(x);
        None
    });
    if let (Some(d), Some(debut)) = (effet, e.debut_le) {
        if d < debut {
            erreurs.push((
                "sq-effet",
                format!(
                    "L'enseignement a commencé le {} : la sortie ne peut pas être antérieure.",
                    date_courte(debut)
                ),
            ));
        }
    }
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(ModificationEnseignementsDto {
        annee_id: e.annee_id,
        ajouter: Vec::new(),
        quitter: vec![SortieEnseignementDto {
            offre_id: e.offre_id,
            fin_nature: fin_nature.to_string(),
            motif: m.to_string(),
        }],
        effet,
        exiger_complet: false,
        apercu,
    })
}

/// Décision d'admission : l'avis est obligatoire pour accepter (le serveur exige un avis favorable pour une offre non
/// libre) ; le motif est facultatif ; la capacité ne se dépasse que sur demande expresse.
pub fn composer_decision(
    accepter: bool,
    avis: &str,
    effet: &str,
    motif: &str,
    forcer_capacite: bool,
) -> Result<DecisionEnseignementDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    if !avis.is_empty() && !AVIS.iter().any(|(c, _)| *c == avis) {
        erreurs.push(("de-avis", "Cet avis n'existe pas.".to_string()));
    }
    let effet = lire_date(effet, "de-effet").unwrap_or_else(|x| {
        erreurs.push(x);
        None
    });
    let m = motif.trim();
    if m.chars().count() > 300 {
        erreurs.push((
            "de-motif",
            "Le motif est limité à 300 caractères.".to_string(),
        ));
    }
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(DecisionEnseignementDto {
        decision: if accepter { "accepter" } else { "refuser" }.to_string(),
        avis: (!avis.is_empty()).then(|| avis.to_string()),
        effet,
        motif: (!m.is_empty()).then(|| m.to_string()),
        forcer_capacite: accepter && forcer_capacite,
    })
}

/// Écarts aux règles, bloquants d'abord, une phrase chacun.
pub fn phrases_violations(v: &[ViolationChoixDto]) -> Vec<String> {
    let mut tries: Vec<&ViolationChoixDto> = v.iter().collect();
    tries.sort_by_key(|x| !x.bloquant);
    tries
        .into_iter()
        .map(|x| {
            if x.bloquant {
                format!("Bloquant : {}", x.message)
            } else {
                format!("À savoir : {}", x.message)
            }
        })
        .collect()
}

pub fn a_un_bloquant(v: &[ViolationChoixDto]) -> bool {
    v.iter().any(|x| x.bloquant)
}

/// La capacité atteinte peut se dépasser sur demande expresse : seul écart bloquant à pouvoir l'être.
pub fn capacite_en_cause(v: &[ViolationChoixDto]) -> bool {
    v.iter().any(|x| x.code == "capacite_atteinte")
}

pub fn libelle_cause(cause: &str) -> &'static str {
    match cause {
        "sans_groupe" => "Suit l'enseignement sans être dans un groupe",
        "plusieurs_groupes" => "Suit l'enseignement dans plusieurs groupes",
        "groupe_sans_choix" => "Membre d'un groupe sans suivre l'enseignement",
        "offre_sans_groupe" => "Enseignement par groupe sans aucun groupe associé",
        _ => "Cause inconnue",
    }
}

/// Incohérences comptées par cause (ordre stable : celui des causes connues), les causes sans cas sont omises.
pub fn compter_incoherences(v: &[IncoherenceEnseignementDto]) -> Vec<(&'static str, usize)> {
    let mut n: HashMap<&str, usize> = HashMap::new();
    for i in v {
        *n.entry(i.cause.as_str()).or_default() += 1;
    }
    [
        "sans_groupe",
        "plusieurs_groupes",
        "groupe_sans_choix",
        "offre_sans_groupe",
    ]
    .iter()
    .filter_map(|c| n.get(c).map(|k| (libelle_cause(c), *k)))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    fn ens(code: &str, etat: &str) -> EnseignementEleveDto {
        EnseignementEleveDto {
            id: Uuid::from_u128(1),
            annee_id: Uuid::from_u128(2),
            offre_id: Uuid::from_u128(3),
            offre_code: code.into(),
            offre_libelle: format!("Enseignement {code}"),
            matiere_id: None,
            modalite: "option_facultative".into(),
            etat: etat.into(),
            choisi_le: d(9, 1),
            debut_le: (etat == "accepte" || etat == "quitte").then(|| d(9, 8)),
            quitte_le: (etat == "quitte").then(|| d(1, 15)),
            fin_nature: (etat == "quitte").then(|| "changement_en_cours_annee".to_string()),
            motif: None,
            avis: None,
            source: "saisie".into(),
        }
    }

    fn violation(code: &str, bloquant: bool, message: &str) -> ViolationChoixDto {
        ViolationChoixDto {
            code: code.into(),
            bloquant,
            offre_id: None,
            regle_id: None,
            message: message.into(),
        }
    }

    #[test]
    fn les_libelles_couvrent_les_valeurs_du_serveur() {
        for e in ["choisi", "accepte", "refuse", "retire", "quitte"] {
            assert_ne!(libelle_etat(e), "État inconnu", "{e}");
        }
        assert_eq!(libelle_etat("?"), "État inconnu");
        for f in [
            "changement_en_cours_annee",
            "abandon_fin_premiere",
            "fermeture_offre",
            "depart",
            "correction",
        ] {
            assert_ne!(libelle_fin(f), "Nature de fin inconnue", "{f}");
        }
        for s in ["saisie", "reprise_option", "famille", "inscription"] {
            assert_ne!(libelle_source(s), "Source inconnue", "{s}");
        }
        assert_eq!(libelle_avis("reserve"), "Réservé");
        assert_eq!(FINS_MANUELLES.len(), 4);
    }

    #[test]
    fn les_dates_et_la_sortie_se_disent() {
        assert_eq!(
            libelle_dates(&ens("LATIN", "choisi")),
            "choisi le 01/09/2026"
        );
        assert_eq!(
            libelle_dates(&ens("LATIN", "accepte")),
            "depuis le 08/09/2026"
        );
        assert_eq!(
            libelle_dates(&ens("LATIN", "quitte")),
            "du 08/09/2026 au 15/01/2026"
        );
        let mut q = ens("LATIN", "quitte");
        assert_eq!(libelle_sortie(&q).unwrap(), "Changement en cours d'année");
        q.motif = Some("Trop chargé".into());
        assert_eq!(
            libelle_sortie(&q).unwrap(),
            "Changement en cours d'année : Trop chargé"
        );
        assert!(libelle_sortie(&ens("LATIN", "accepte")).is_none());
    }

    #[test]
    fn le_tri_met_les_decisions_en_attente_d_abord() {
        let v = trier(vec![
            ens("ZZ", "quitte"),
            ens("B", "accepte"),
            ens("A", "accepte"),
            ens("M", "choisi"),
        ]);
        let codes: Vec<&str> = v.iter().map(|e| e.offre_code.as_str()).collect();
        assert_eq!(codes, vec!["M", "A", "B", "ZZ"]);
        assert!(en_attente(&v[0]) && quittable(&v[1]) && !quittable(&v[3]));
        assert_eq!(
            resume_enseignements(&v),
            "2 enseignements suivis, 1 en attente de décision."
        );
        assert_eq!(resume_enseignements(&[]), "Aucun enseignement.");
        assert_eq!(
            resume_enseignements(&[ens("A", "accepte")]),
            "1 enseignement suivi."
        );
    }

    fn offre(code: &str, ordre: i16, ferme: bool) -> OffreDto {
        OffreDto {
            id: Uuid::from_u128(u128::from(ordre as u16) + 100),
            annee_id: Uuid::nil(),
            code: code.into(),
            libelle: format!("Offre {code}"),
            matiere_id: None,
            modalite: "option_facultative".into(),
            code_modalite_election: None,
            admission: "libre".into(),
            hors_contrat: false,
            capacite: None,
            ouvert_aux_voeux: true,
            public_type: "classe".into(),
            date_limite_choix: None,
            ordre,
            source: "saisie".into(),
            ferme_le: ferme.then(chrono::Utc::now),
            ferme_motif: None,
            niveau_ids: vec![],
            mef_ids: vec![],
            groupe_ids: vec![],
            prerequis: vec![],
            nb_suivis: 0,
            nb_en_attente: 0,
        }
    }

    #[test]
    fn les_offres_ajoutables_excluent_fermees_et_deja_choisies() {
        let a = offre("LATIN", 2, false);
        let b = offre("GREC", 1, false);
        let c = offre("FERMEE", 3, true);
        let mut deja = ens("LATIN", "accepte");
        deja.offre_id = a.id;
        let v = offres_ajoutables(&[a.clone(), b.clone(), c], &[deja.clone()]);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].code, "GREC");
        deja.etat = "quitte".into();
        assert_eq!(
            offres_ajoutables(&[a, b], &[deja]).len(),
            2,
            "un enseignement quitté se rechoisit"
        );
        let o = options_offres(&v);
        assert_eq!(o[0].0, "");
        assert_eq!(o[1].1, "GREC — Offre GREC");
    }

    #[test]
    fn l_ajout_demande_une_offre_et_garde_la_forme_du_serveur() {
        let a = Uuid::from_u128(9);
        let e = composer_ajout(a, "", "demain", false, true).unwrap_err();
        let champs: Vec<&str> = e.iter().map(|(c, _)| *c).collect();
        assert_eq!(champs, vec!["ea-offre", "ea-effet"]);
        let o = Uuid::from_u128(5);
        let m = composer_ajout(a, &o.to_string(), "2026-10-01", true, true).unwrap();
        assert!(m.apercu && m.quitter.is_empty());
        assert_eq!(m.ajouter[0].offre_id, o);
        assert!(m.ajouter[0].forcer_capacite);
        assert_eq!(m.effet, Some(d(10, 1)));
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["annee_id"], a.to_string());
        assert_eq!(json["exiger_complet"], false);
        assert!(json["effet"].is_string());
    }

    #[test]
    fn la_sortie_exige_nature_motif_et_date_coherente() {
        let e = ens("LATIN", "accepte");
        let err = composer_sortie(&e, "fermeture_offre", " ", "2026-09-01", true).unwrap_err();
        let champs: Vec<&str> = err.iter().map(|(c, _)| *c).collect();
        assert_eq!(champs, vec!["sq-fin", "sq-motif", "sq-effet"]);
        let m = composer_sortie(&e, "depart", " Déménagement ", "", false).unwrap();
        assert!(!m.apercu && m.ajouter.is_empty() && m.effet.is_none());
        assert_eq!(m.quitter[0].motif, "Déménagement");
        assert_eq!(m.quitter[0].offre_id, e.offre_id);
        assert_eq!(m.annee_id, e.annee_id);
        assert!(composer_sortie(&e, "depart", &"x".repeat(301), "", true).is_err());
    }

    #[test]
    fn la_decision_garde_l_avis_et_ne_force_la_capacite_qu_en_acceptant() {
        let r = composer_decision(false, "", "", "", true).unwrap();
        assert_eq!(r.decision, "refuser");
        assert!(!r.forcer_capacite && r.avis.is_none() && r.motif.is_none());
        let a =
            composer_decision(true, "favorable", "2026-10-01", " Dossier complet ", true).unwrap();
        assert_eq!(a.decision, "accepter");
        assert_eq!(a.avis.as_deref(), Some("favorable"));
        assert!(a.forcer_capacite);
        assert_eq!(a.motif.as_deref(), Some("Dossier complet"));
        assert!(composer_decision(true, "peut-être", "", "", false).is_err());
        assert!(composer_decision(true, "", "x", "", false).is_err());
    }

    #[test]
    fn les_ecarts_se_disent_bloquants_d_abord() {
        let v = vec![
            violation(
                "regle_min",
                false,
                "Un seul enseignement sur deux demandés.",
            ),
            violation("capacite_atteinte", true, "Capacité atteinte."),
        ];
        assert_eq!(
            phrases_violations(&v),
            vec![
                "Bloquant : Capacité atteinte.",
                "À savoir : Un seul enseignement sur deux demandés."
            ]
        );
        assert!(a_un_bloquant(&v) && capacite_en_cause(&v));
        assert!(!a_un_bloquant(&v[..1]) && !capacite_en_cause(&v[..1]));
    }

    #[test]
    fn les_incoherences_se_comptent_par_cause() {
        let i = |cause: &str| IncoherenceEnseignementDto {
            cause: cause.into(),
            eleve_id: None,
            offre_id: Uuid::nil(),
            enseignement_id: None,
            nb_groupes: 0,
        };
        let v = vec![
            i("groupe_sans_choix"),
            i("sans_groupe"),
            i("groupe_sans_choix"),
            i("autre"),
        ];
        assert_eq!(
            compter_incoherences(&v),
            vec![
                ("Suit l'enseignement sans être dans un groupe", 1),
                ("Membre d'un groupe sans suivre l'enseignement", 2)
            ]
        );
        assert!(compter_incoherences(&[]).is_empty());
    }
}
