//! Logique d'écran pure de la création des offres, des prérequis, des règles de choix et des incompatibilités (sans
//! Leptos ni réseau), testée en natif. Le serveur décide de tout (droits, cibles valides, année non close, règles) ;
//! ces fonctions préparent libellés, comparaisons et saisies.

use chrono::NaiveDate;
use ent_types::structure_offre::{
    IncompatibiliteDto, IncompatibiliteSaisieDto, MatiereDto, OffreDto, OffreModifDto,
    OffreSaisieDto, PrerequisDto, PrerequisSaisieDto, RegleChoixDto, RegleChoixSaisieDto,
};
use uuid::Uuid;

pub use crate::modules::matieres_offre::modele::{
    code_valide, libelle_admission, libelle_modalite, libelle_public, ADMISSIONS, MODALITES,
    PUBLICS,
};

pub type ErreurChamp = (&'static str, String);

/// Types de prérequis (`TYPES_PREREQUIS`).
pub const TYPES_PREREQUIS: [(&str, &str); 2] = [
    ("offre_meme_annee", "Un autre enseignement de la même année"),
    (
        "matiere_annee_precedente",
        "Une matière suivie l'année précédente",
    ),
];

/// Saisie brute du formulaire d'une offre (texte, validé à l'envoi).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormOffre {
    pub code: String,
    pub libelle: String,
    pub matiere: String,
    pub modalite: String,
    pub election: String,
    pub admission: String,
    pub public_type: String,
    pub capacite: String,
    pub date_limite: String,
    pub ordre: String,
    pub hors_contrat: bool,
    pub ouvert_voeux: bool,
    pub niveaux: Vec<Uuid>,
    pub mefs: Vec<Uuid>,
}

impl FormOffre {
    /// Valeurs par défaut d'une création : admission libre, public groupe.
    pub fn nouveau() -> Self {
        Self {
            modalite: "option_facultative".to_string(),
            admission: "libre".to_string(),
            public_type: "groupe".to_string(),
            ..Default::default()
        }
    }

    /// Préremplit le formulaire d'une offre existante.
    pub fn depuis(o: &OffreDto) -> Self {
        Self {
            code: o.code.clone(),
            libelle: o.libelle.clone(),
            matiere: o.matiere_id.map(|m| m.to_string()).unwrap_or_default(),
            modalite: o.modalite.clone(),
            election: o.code_modalite_election.clone().unwrap_or_default(),
            admission: o.admission.clone(),
            public_type: o.public_type.clone(),
            capacite: o.capacite.map(|c| c.to_string()).unwrap_or_default(),
            date_limite: o
                .date_limite_choix
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default(),
            ordre: o.ordre.to_string(),
            hors_contrat: o.hors_contrat,
            ouvert_voeux: o.ouvert_aux_voeux,
            niveaux: o.niveau_ids.clone(),
            mefs: o.mef_ids.clone(),
        }
    }
}

fn facultatif(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Champs communs à la création et à la modification : libellé, listes fermées, capacité, date limite, ordre, code
/// d'élection. Renvoie les valeurs lues (capacité, date, ordre) ou les erreurs par champ.
#[allow(clippy::type_complexity)]
fn controler(
    f: &FormOffre,
) -> Result<(Option<i32>, Option<NaiveDate>, Option<i16>, Option<String>), Vec<ErreurChamp>> {
    let mut e: Vec<ErreurChamp> = Vec::new();
    let libelle = f.libelle.trim();
    if libelle.is_empty() {
        e.push(("of-libelle", "Le libellé est obligatoire.".to_string()));
    } else if libelle.chars().count() > 160 {
        e.push((
            "of-libelle",
            "Le libellé est limité à 160 caractères.".to_string(),
        ));
    }
    if !MODALITES.iter().any(|(c, _)| *c == f.modalite) {
        e.push(("of-modalite", "Choisissez une modalité.".to_string()));
    }
    if !ADMISSIONS.iter().any(|(c, _)| *c == f.admission) {
        e.push(("of-admission", "Choisissez une admission.".to_string()));
    }
    if !PUBLICS.iter().any(|(c, _)| *c == f.public_type) {
        e.push(("of-public", "Choisissez le public.".to_string()));
    }
    let capacite = match f.capacite.trim() {
        "" => None,
        t => match t.parse::<i32>() {
            Ok(c) if c >= 0 => Some(c),
            _ => {
                e.push((
                    "of-capacite",
                    "La capacité est un nombre entier, zéro ou plus.".to_string(),
                ));
                None
            }
        },
    };
    let date = match f.date_limite.trim() {
        "" => None,
        t => match NaiveDate::parse_from_str(t, "%Y-%m-%d") {
            Ok(d) => Some(d),
            Err(_) => {
                e.push(("of-limite", "La date n'est pas valide.".to_string()));
                None
            }
        },
    };
    let ordre = match f.ordre.trim() {
        "" => None,
        t => match t.parse::<i16>() {
            Ok(o) => Some(o),
            Err(_) => {
                e.push(("of-ordre", "L'ordre est un nombre entier.".to_string()));
                None
            }
        },
    };
    let election = facultatif(&f.election);
    if let Some(c) = &election {
        if c.chars().count() > 10 || !c.chars().all(|x| x.is_ascii_alphanumeric()) {
            e.push((
                "of-election",
                "Le code d'élection tient en 10 lettres ou chiffres au plus.".to_string(),
            ));
        }
    }
    if e.is_empty() {
        Ok((capacite, date, ordre, election))
    } else {
        Err(e)
    }
}

/// Création d'une offre ; le code se met en majuscules côté serveur.
pub fn composer_creation(
    annee_id: Uuid,
    f: &FormOffre,
) -> Result<OffreSaisieDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    let code = f.code.trim();
    if code.is_empty() {
        erreurs.push(("of-code", "Le code est obligatoire.".to_string()));
    } else if code.chars().count() > 40 {
        erreurs.push(("of-code", "Le code est limité à 40 caractères.".to_string()));
    } else if !code_valide(code) {
        erreurs.push((
            "of-code",
            "Le code n'admet que lettres, chiffres, « _ », « - » et « . ».".to_string(),
        ));
    }
    let lues = match controler(f) {
        Ok(l) => Some(l),
        Err(e) => {
            erreurs.extend(e);
            None
        }
    };
    let Some((capacite, date, ordre, election)) = lues else {
        return Err(erreurs);
    };
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(OffreSaisieDto {
        annee_id,
        code: code.to_string(),
        libelle: f.libelle.trim().to_string(),
        matiere_id: f.matiere.parse::<Uuid>().ok(),
        modalite: f.modalite.clone(),
        code_modalite_election: election,
        admission: Some(f.admission.clone()),
        hors_contrat: f.hors_contrat,
        capacite,
        ouvert_aux_voeux: f.ouvert_voeux,
        public_type: Some(f.public_type.clone()),
        date_limite_choix: date,
        ordre,
        niveau_ids: f.niveaux.clone(),
        mef_ids: f.mefs.clone(),
    })
}

fn memes_ids(a: &[Uuid], b: &[Uuid]) -> bool {
    let (mut x, mut y) = (a.to_vec(), b.to_vec());
    x.sort();
    y.sort();
    x == y
}

/// Modification : seuls les champs changés partent ; vider la matière, la capacité ou la date limite les efface ;
/// les cibles ne sont envoyées que si elles changent (elles remplacent les précédentes). `None` si rien n'a changé.
/// Le code d'une offre ne se modifie pas.
pub fn composer_modification(
    actuelle: &OffreDto,
    f: &FormOffre,
) -> Result<Option<OffreModifDto>, Vec<ErreurChamp>> {
    let (capacite, date, ordre, election) = controler(f)?;
    let matiere = f.matiere.parse::<Uuid>().ok();
    let mut m = OffreModifDto::default();
    let libelle = f.libelle.trim();
    if libelle != actuelle.libelle {
        m.libelle = Some(libelle.to_string());
    }
    if matiere != actuelle.matiere_id {
        match matiere {
            Some(id) => m.matiere_id = Some(id),
            None => m.retirer_matiere = true,
        }
    }
    if f.modalite != actuelle.modalite {
        m.modalite = Some(f.modalite.clone());
    }
    // Le code d'élection ne s'efface pas : seul un nouveau code est envoyé.
    if election.is_some() && election != actuelle.code_modalite_election {
        m.code_modalite_election = election;
    }
    if f.admission != actuelle.admission {
        m.admission = Some(f.admission.clone());
    }
    if f.hors_contrat != actuelle.hors_contrat {
        m.hors_contrat = Some(f.hors_contrat);
    }
    if capacite != actuelle.capacite {
        match capacite {
            Some(c) => m.capacite = Some(c),
            None => m.retirer_capacite = true,
        }
    }
    if f.ouvert_voeux != actuelle.ouvert_aux_voeux {
        m.ouvert_aux_voeux = Some(f.ouvert_voeux);
    }
    if f.public_type != actuelle.public_type {
        m.public_type = Some(f.public_type.clone());
    }
    if date != actuelle.date_limite_choix {
        match date {
            Some(d) => m.date_limite_choix = Some(d),
            None => m.retirer_date_limite = true,
        }
    }
    if let Some(o) = ordre {
        if o != actuelle.ordre {
            m.ordre = Some(o);
        }
    }
    if !memes_ids(&f.niveaux, &actuelle.niveau_ids) {
        m.niveau_ids = Some(f.niveaux.clone());
    }
    if !memes_ids(&f.mefs, &actuelle.mef_ids) {
        m.mef_ids = Some(f.mefs.clone());
    }
    Ok((m != OffreModifDto::default()).then_some(m))
}

/// Prérequis : selon le type, une autre offre de la même année (différente de l'offre) ou une matière.
pub fn composer_prerequis(
    offre_id: Uuid,
    type_prerequis: &str,
    offre: &str,
    matiere: &str,
    bloquant: bool,
) -> Result<PrerequisSaisieDto, Vec<ErreurChamp>> {
    match type_prerequis {
        "offre_meme_annee" => match offre.parse::<Uuid>() {
            Ok(o) if o == offre_id => Err(vec![(
                "pr-offre",
                "Un enseignement ne peut pas être son propre prérequis.".to_string(),
            )]),
            Ok(o) => Ok(PrerequisSaisieDto {
                r#type: type_prerequis.to_string(),
                prerequis_offre_id: Some(o),
                prerequis_matiere_id: None,
                bloquant,
            }),
            Err(_) => Err(vec![(
                "pr-offre",
                "Choisissez un enseignement.".to_string(),
            )]),
        },
        "matiere_annee_precedente" => match matiere.parse::<Uuid>() {
            Ok(m) => Ok(PrerequisSaisieDto {
                r#type: type_prerequis.to_string(),
                prerequis_offre_id: None,
                prerequis_matiere_id: Some(m),
                bloquant,
            }),
            Err(_) => Err(vec![("pr-matiere", "Choisissez une matière.".to_string())]),
        },
        _ => Err(vec![(
            "pr-type",
            "Choisissez le type de prérequis.".to_string(),
        )]),
    }
}

/// « Latin (même année) — bloquant », « Mathématiques (année précédente) — à titre d'avertissement ».
pub fn libelle_prerequis(p: &PrerequisDto, offres: &[OffreDto], matieres: &[MatiereDto]) -> String {
    let cible = match (p.prerequis_offre_id, p.prerequis_matiere_id) {
        (Some(o), _) => offres
            .iter()
            .find(|x| x.id == o)
            .map(|x| format!("{} — {} (même année)", x.code, x.libelle))
            .unwrap_or_else(|| "Enseignement inconnu (même année)".to_string()),
        (_, Some(m)) => matieres
            .iter()
            .find(|x| x.id == m)
            .map(|x| format!("{} (année précédente)", x.libelle))
            .unwrap_or_else(|| "Matière inconnue (année précédente)".to_string()),
        _ => "Prérequis incomplet".to_string(),
    };
    if p.bloquant {
        format!("{cible} — bloquant")
    } else {
        format!("{cible} — avertissement")
    }
}

/// Options d'une liste d'offres : (identifiant, « CODE — libellé »), les offres fermées omises, triées par ordre puis code.
pub fn options_offres(
    offres: &[OffreDto],
    vide: &str,
    sauf: Option<Uuid>,
) -> Vec<(String, String)> {
    let mut v: Vec<&OffreDto> = offres
        .iter()
        .filter(|o| o.ferme_le.is_none() && Some(o.id) != sauf)
        .collect();
    v.sort_by(|a, b| {
        a.ordre
            .cmp(&b.ordre)
            .then_with(|| a.code.to_uppercase().cmp(&b.code.to_uppercase()))
    });
    let mut out = vec![(String::new(), vide.to_string())];
    out.extend(
        v.into_iter()
            .map(|o| (o.id.to_string(), format!("{} — {}", o.code, o.libelle))),
    );
    out
}

fn code_offre(id: Uuid, offres: &[OffreDto]) -> String {
    offres
        .iter()
        .find(|o| o.id == id)
        .map(|o| o.code.clone())
        .unwrap_or_else(|| "enseignement inconnu".to_string())
}

/// Règle de choix, une phrase : « Langue 2 : exactement 1 parmi ESP, ALL — bloquante ».
pub fn phrase_regle(r: &RegleChoixDto, offres: &[OffreDto]) -> String {
    let parmi: Vec<String> = r.offre_ids.iter().map(|o| code_offre(*o, offres)).collect();
    let quantite = match (r.min, r.max) {
        (min, Some(max)) if min == max => format!("exactement {min}"),
        (0, Some(max)) => format!("au plus {max}"),
        (min, Some(max)) => format!("entre {min} et {max}"),
        (0, None) => "aucune contrainte de nombre".to_string(),
        (min, None) => format!("au moins {min}"),
    };
    format!(
        "{} : {quantite} parmi {} — {}",
        r.libelle,
        parmi.join(", "),
        if r.bloquant {
            "bloquante"
        } else {
            "avertissement"
        }
    )
}

/// À qui la règle s'applique : un niveau, un MEF ou toute l'année (noms fournis par l'appelant).
pub fn portee_regle(r: &RegleChoixDto, niveau: Option<&str>, mef: Option<&str>) -> String {
    match (r.niveau_id, r.mef_id) {
        (Some(_), _) => format!("Niveau {}", niveau.unwrap_or("inconnu")),
        (_, Some(_)) => format!("MEF {}", mef.unwrap_or("inconnu")),
        _ => "Toute l'année".to_string(),
    }
}

/// Règle saisie : libellé, 1 à 50 offres distinctes, minimum entre 0 et le nombre d'offres, maximum d'au moins le
/// minimum (et d'au moins 1) ; niveau et MEF s'excluent.
#[allow(clippy::too_many_arguments)]
pub fn composer_regle(
    annee_id: Uuid,
    niveau: &str,
    mef: &str,
    libelle: &str,
    offres: &[Uuid],
    min: &str,
    max: &str,
    bloquant: bool,
) -> Result<RegleChoixSaisieDto, Vec<ErreurChamp>> {
    let mut e: Vec<ErreurChamp> = Vec::new();
    let l = libelle.trim();
    if l.is_empty() {
        e.push(("rc-libelle", "Le libellé est obligatoire.".to_string()));
    } else if l.chars().count() > 160 {
        e.push((
            "rc-libelle",
            "Le libellé est limité à 160 caractères.".to_string(),
        ));
    }
    if offres.is_empty() {
        e.push(("rc-offres", "Cochez au moins un enseignement.".to_string()));
    } else if offres.len() > 50 {
        e.push((
            "rc-offres",
            "Une règle porte sur 50 enseignements au plus.".to_string(),
        ));
    }
    let (n, m) = (niveau.parse::<Uuid>().ok(), mef.parse::<Uuid>().ok());
    if n.is_some() && m.is_some() {
        e.push((
            "rc-niveau",
            "Une règle vise un niveau ou un MEF, pas les deux.".to_string(),
        ));
    }
    let minimum = match min.trim() {
        "" => Some(0),
        t => match t.parse::<i16>() {
            Ok(v) if v >= 0 => Some(v),
            _ => {
                e.push((
                    "rc-min",
                    "Le minimum est un nombre entier, zéro ou plus.".to_string(),
                ));
                None
            }
        },
    };
    let maximum = match max.trim() {
        "" => None,
        t => match t.parse::<i16>() {
            Ok(v) if v >= 1 => Some(v),
            _ => {
                e.push((
                    "rc-max",
                    "Le maximum est un nombre entier, un ou plus.".to_string(),
                ));
                None
            }
        },
    };
    if let Some(mn) = minimum {
        if !offres.is_empty() && usize::from(mn.unsigned_abs()) > offres.len() {
            e.push((
                "rc-min",
                "Le minimum dépasse le nombre d'enseignements cochés.".to_string(),
            ));
        }
        if let Some(mx) = maximum {
            if mx < mn {
                e.push((
                    "rc-max",
                    "Le maximum ne peut pas être inférieur au minimum.".to_string(),
                ));
            }
        }
    }
    if !e.is_empty() {
        return Err(e);
    }
    Ok(RegleChoixSaisieDto {
        annee_id,
        niveau_id: n,
        mef_id: m,
        libelle: l.to_string(),
        offre_ids: offres.to_vec(),
        min: minimum.unwrap_or(0),
        max: maximum,
        bloquant,
    })
}

/// Incompatibilité : deux enseignements différents.
pub fn composer_incompatibilite(
    a: &str,
    b: &str,
    motif: &str,
    bloquant: bool,
) -> Result<IncompatibiliteSaisieDto, Vec<ErreurChamp>> {
    let mut e: Vec<ErreurChamp> = Vec::new();
    let (oa, ob) = (a.parse::<Uuid>().ok(), b.parse::<Uuid>().ok());
    if oa.is_none() {
        e.push(("ic-a", "Choisissez le premier enseignement.".to_string()));
    }
    if ob.is_none() {
        e.push(("ic-b", "Choisissez le second enseignement.".to_string()));
    }
    if oa.is_some() && oa == ob {
        e.push((
            "ic-b",
            "Les deux enseignements doivent être différents.".to_string(),
        ));
    }
    let m = motif.trim();
    if m.chars().count() > 300 {
        e.push((
            "ic-motif",
            "Le motif est limité à 300 caractères.".to_string(),
        ));
    }
    if !e.is_empty() {
        return Err(e);
    }
    Ok(IncompatibiliteSaisieDto {
        offre_a: oa.expect("vérifié"),
        offre_b: ob.expect("vérifié"),
        motif: (!m.is_empty()).then(|| m.to_string()),
        bloquant,
    })
}

/// « ESP ↔ ALL — bloquante : même créneau ».
pub fn phrase_incompatibilite(i: &IncompatibiliteDto, offres: &[OffreDto]) -> String {
    let base = format!(
        "{} ↔ {} — {}",
        code_offre(i.offre_a, offres),
        code_offre(i.offre_b, offres),
        if i.bloquant {
            "bloquante"
        } else {
            "avertissement"
        }
    );
    match i.motif.as_deref().filter(|m| !m.trim().is_empty()) {
        Some(m) => format!("{base} : {m}"),
        None => base,
    }
}

pub fn est_archivee_regle(r: &RegleChoixDto) -> bool {
    r.archivee_le.is_some()
}

pub fn est_archivee_incompatibilite(i: &IncompatibiliteDto) -> bool {
    i.archivee_le.is_some()
}

pub fn resume(n: usize, singulier: &str, pluriel: &str) -> String {
    match n {
        0 => format!("Aucune {singulier}."),
        1 => format!("1 {singulier}."),
        n => format!("{n} {pluriel}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offre(code: &str, ordre: i16) -> OffreDto {
        OffreDto {
            id: Uuid::from_u128(u128::from(ordre as u16) + 1000),
            annee_id: Uuid::nil(),
            code: code.into(),
            libelle: format!("Offre {code}"),
            matiere_id: None,
            modalite: "langue_2".into(),
            code_modalite_election: None,
            admission: "libre".into(),
            hors_contrat: false,
            capacite: Some(24),
            ouvert_aux_voeux: true,
            public_type: "groupe".into(),
            date_limite_choix: NaiveDate::from_ymd_opt(2026, 6, 15),
            ordre,
            source: "saisie".into(),
            ferme_le: None,
            ferme_motif: None,
            niveau_ids: vec![Uuid::from_u128(1)],
            mef_ids: vec![],
            groupe_ids: vec![],
            prerequis: vec![],
            nb_suivis: 0,
            nb_en_attente: 0,
        }
    }

    fn form() -> FormOffre {
        FormOffre {
            code: "esp-lv2".into(),
            libelle: "Espagnol LV2".into(),
            ..FormOffre::nouveau()
        }
    }

    #[test]
    fn les_listes_fermees_couvrent_les_valeurs_du_serveur() {
        assert_eq!(TYPES_PREREQUIS.len(), 2);
        assert_eq!(MODALITES.len(), 10);
        assert_eq!(ADMISSIONS.len(), 4);
        assert_eq!(libelle_public("classe"), "Classe entière");
    }

    #[test]
    fn la_creation_controle_code_libelle_et_nombres() {
        let a = Uuid::from_u128(1);
        let mut f = FormOffre {
            code: "a b".into(),
            capacite: "-3".into(),
            date_limite: "15/06".into(),
            ordre: "x".into(),
            election: "A-1".into(),
            modalite: String::new(),
            ..FormOffre::default()
        };
        let e = composer_creation(a, &f).unwrap_err();
        let champs: Vec<&str> = e.iter().map(|(c, _)| *c).collect();
        assert_eq!(
            champs,
            vec![
                "of-code",
                "of-libelle",
                "of-modalite",
                "of-admission",
                "of-public",
                "of-capacite",
                "of-limite",
                "of-ordre",
                "of-election"
            ]
        );
        f = form();
        let s = composer_creation(a, &f).unwrap();
        assert_eq!(s.code, "esp-lv2");
        assert_eq!(s.admission.as_deref(), Some("libre"));
        assert_eq!(s.public_type.as_deref(), Some("groupe"));
        assert!(s.capacite.is_none() && s.ordre.is_none() && s.matiere_id.is_none());
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["niveau_ids"], serde_json::json!([]));
        assert!(json["date_limite_choix"].is_null());
    }

    #[test]
    fn la_modification_n_envoie_que_ce_qui_change() {
        let o = offre("ESP", 2);
        assert!(composer_modification(&o, &FormOffre::depuis(&o))
            .unwrap()
            .is_none());
        let mut f = FormOffre::depuis(&o);
        f.libelle = " Espagnol ".into();
        f.capacite = "30".into();
        f.hors_contrat = true;
        let m = composer_modification(&o, &f).unwrap().unwrap();
        assert_eq!(m.libelle.as_deref(), Some("Espagnol"));
        assert_eq!(m.capacite, Some(30));
        assert_eq!(m.hors_contrat, Some(true));
        assert!(m.modalite.is_none() && m.niveau_ids.is_none() && !m.retirer_capacite);
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json.as_object().unwrap().len(), 3, "{json}");
    }

    #[test]
    fn vider_un_champ_facultatif_l_efface_et_les_cibles_remplacent() {
        let mut o = offre("ESP", 2);
        o.matiere_id = Some(Uuid::from_u128(77));
        let mut f = FormOffre::depuis(&o);
        f.matiere = String::new();
        f.capacite = String::new();
        f.date_limite = String::new();
        f.niveaux = vec![];
        let m = composer_modification(&o, &f).unwrap().unwrap();
        assert!(m.retirer_matiere && m.retirer_capacite && m.retirer_date_limite);
        assert!(m.matiere_id.is_none() && m.capacite.is_none() && m.date_limite_choix.is_none());
        assert_eq!(
            m.niveau_ids,
            Some(vec![]),
            "des cibles vides remplacent les précédentes"
        );
        assert!(m.mef_ids.is_none());
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["retirer_matiere"], true);
    }

    #[test]
    fn le_prerequis_depend_du_type() {
        let o = Uuid::from_u128(5);
        let autre = Uuid::from_u128(6);
        assert!(composer_prerequis(o, "offre_meme_annee", &o.to_string(), "", true).is_err());
        assert!(composer_prerequis(o, "offre_meme_annee", "", "", true).is_err());
        let p = composer_prerequis(o, "offre_meme_annee", &autre.to_string(), "", false).unwrap();
        assert_eq!(
            (p.prerequis_offre_id, p.prerequis_matiere_id, p.bloquant),
            (Some(autre), None, false)
        );
        let m = composer_prerequis(o, "matiere_annee_precedente", "", &autre.to_string(), true)
            .unwrap();
        assert_eq!(
            (m.prerequis_offre_id, m.prerequis_matiere_id),
            (None, Some(autre))
        );
        assert!(composer_prerequis(o, "matiere_annee_precedente", "", "", true).is_err());
        assert_eq!(
            composer_prerequis(o, "?", "", "", true).unwrap_err()[0].0,
            "pr-type"
        );
        assert_eq!(
            serde_json::to_value(&p).unwrap()["type"],
            "offre_meme_annee"
        );
    }

    #[test]
    fn le_prerequis_se_dit_avec_des_noms_jamais_des_identifiants() {
        let latin = offre("LATIN", 1);
        let p = PrerequisDto {
            id: Uuid::nil(),
            r#type: "offre_meme_annee".into(),
            prerequis_offre_id: Some(latin.id),
            prerequis_matiere_id: None,
            bloquant: true,
        };
        assert_eq!(
            libelle_prerequis(&p, &[latin], &[]),
            "LATIN — Offre LATIN (même année) — bloquant"
        );
        let q = PrerequisDto {
            prerequis_offre_id: None,
            prerequis_matiere_id: Some(Uuid::from_u128(9)),
            bloquant: false,
            ..p
        };
        assert_eq!(
            libelle_prerequis(&q, &[], &[]),
            "Matière inconnue (année précédente) — avertissement"
        );
    }

    #[test]
    fn les_options_omettent_les_offres_fermees_et_l_offre_courante() {
        let (a, b) = (offre("B", 2), offre("A", 1));
        let mut c = offre("C", 3);
        c.ferme_le = Some(chrono::Utc::now());
        let o = options_offres(&[a.clone(), b.clone(), c], "Choisir", Some(a.id));
        assert_eq!(o.len(), 2);
        assert_eq!(o[1].1, "A — Offre A");
        assert_eq!(o[0], (String::new(), "Choisir".to_string()));
    }

    fn regle(min: i16, max: Option<i16>, offres: Vec<Uuid>, bloquant: bool) -> RegleChoixDto {
        RegleChoixDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            niveau_id: None,
            mef_id: None,
            libelle: "Langue 2".into(),
            offre_ids: offres,
            min,
            max,
            bloquant,
            archivee_le: None,
        }
    }

    #[test]
    fn la_regle_se_dit_en_une_phrase() {
        let (a, b) = (offre("ESP", 1), offre("ALL", 2));
        let ids = vec![a.id, b.id];
        let offres = [a, b];
        assert_eq!(
            phrase_regle(&regle(1, Some(1), ids.clone(), true), &offres),
            "Langue 2 : exactement 1 parmi ESP, ALL — bloquante"
        );
        assert!(
            phrase_regle(&regle(0, Some(2), ids.clone(), false), &offres).contains("au plus 2")
        );
        assert!(
            phrase_regle(&regle(1, Some(2), ids.clone(), false), &offres).contains("entre 1 et 2")
        );
        assert!(phrase_regle(&regle(2, None, ids.clone(), false), &offres).contains("au moins 2"));
        assert!(
            phrase_regle(&regle(0, None, vec![Uuid::nil()], false), &offres)
                .contains("enseignement inconnu")
        );
        let mut r = regle(1, None, ids, true);
        assert_eq!(portee_regle(&r, None, None), "Toute l'année");
        r.niveau_id = Some(Uuid::nil());
        assert_eq!(portee_regle(&r, Some("Sixième"), None), "Niveau Sixième");
        assert_eq!(portee_regle(&r, None, None), "Niveau inconnu");
    }

    #[test]
    fn la_saisie_d_une_regle_suit_les_limites_du_serveur() {
        let a = Uuid::from_u128(1);
        let (o1, o2) = (Uuid::from_u128(2), Uuid::from_u128(3));
        let e = composer_regle(a, "", "", " ", &[], "x", "0", true).unwrap_err();
        let champs: Vec<&str> = e.iter().map(|(c, _)| *c).collect();
        assert_eq!(champs, vec!["rc-libelle", "rc-offres", "rc-min", "rc-max"]);
        let n = Uuid::from_u128(8).to_string();
        let e = composer_regle(a, &n, &n, "L", &[o1], "", "", true).unwrap_err();
        assert_eq!(e[0].0, "rc-niveau");
        let e = composer_regle(a, "", "", "L", &[o1, o2], "3", "", true).unwrap_err();
        assert!(e[0].1.contains("dépasse"));
        let e = composer_regle(a, "", "", "L", &[o1, o2], "2", "1", true).unwrap_err();
        assert_eq!(e[0].0, "rc-max");
        let r = composer_regle(a, &n, "", " LV2 ", &[o1, o2], "1", "1", false).unwrap();
        assert_eq!((r.min, r.max, r.bloquant), (1, Some(1), false));
        assert_eq!(r.niveau_id, n.parse::<Uuid>().ok());
        assert_eq!(r.libelle, "LV2");
        let s = composer_regle(a, "", "", "L", &[o1], "", "", true).unwrap();
        assert_eq!((s.min, s.max), (0, None));
        let json = serde_json::to_value(&s).unwrap();
        assert!(json["niveau_id"].is_null() && json["max"].is_null());
    }

    #[test]
    fn l_incompatibilite_demande_deux_enseignements_differents() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let e = composer_incompatibilite("", "", "", true).unwrap_err();
        assert_eq!(
            e.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
            vec!["ic-a", "ic-b"]
        );
        let e = composer_incompatibilite(&a.to_string(), &a.to_string(), "", true).unwrap_err();
        assert!(e[0].1.contains("différents"));
        let i = composer_incompatibilite(&a.to_string(), &b.to_string(), " Même créneau ", false)
            .unwrap();
        assert_eq!((i.offre_a, i.offre_b, i.bloquant), (a, b, false));
        assert_eq!(i.motif.as_deref(), Some("Même créneau"));
        assert!(
            composer_incompatibilite(&a.to_string(), &b.to_string(), "", true)
                .unwrap()
                .motif
                .is_none()
        );
    }

    #[test]
    fn l_incompatibilite_se_dit_avec_les_codes() {
        let (a, b) = (offre("ESP", 1), offre("ALL", 2));
        let i = IncompatibiliteDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            offre_a: a.id,
            offre_b: b.id,
            motif: Some("Même créneau".into()),
            bloquant: true,
            archivee_le: None,
        };
        assert_eq!(
            phrase_incompatibilite(&i, &[a, b]),
            "ESP ↔ ALL — bloquante : Même créneau"
        );
        assert!(!est_archivee_incompatibilite(&i));
        assert_eq!(resume(0, "règle", "règles"), "Aucune règle.");
        assert_eq!(resume(1, "règle", "règles"), "1 règle.");
        assert_eq!(resume(4, "règle", "règles"), "4 règles.");
    }
}
