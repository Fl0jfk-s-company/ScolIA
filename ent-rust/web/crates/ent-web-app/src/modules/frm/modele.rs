//! Formulaires, moteur du socle 18 : libellés, saisies et visibilité des questions. **Aucune règle de gestion** : droits,
//! portée de l'audience, seuil de validation, sensibilité des questions, conditions sans boucle, figement des versions et
//! répondant sont ceux du serveur. L'écran sait seulement refuser une saisie illisible avant de l'envoyer et masquer une
//! question dont la condition n'est pas remplie (le serveur applique les mêmes conditions).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};
use ent_types::frm::{
    FrmFormulaireDto, FrmQuestionDto, FrmStructureDto, NouveauFrmBody, NouvelleQuestionBody,
    ReponseLigneFrm, ValeurFrm,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Taille de page de saisie des options et des lignes d'une grille (une par ligne de texte).
pub const MAX_OPTIONS_SAISIE: usize = 60;

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "brouillon" => "Brouillon",
        "soumis" => "En attente de validation",
        "publie" => "Publié",
        "clos" => "Clos",
        "archive" => "Archivé",
        _ => "—",
    }
}

pub fn ton_statut(s: &str) -> TonEtat {
    match s {
        "publie" => TonEtat::Ok,
        "soumis" => TonEtat::Avertissement,
        "brouillon" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_nature(n: &str) -> &'static str {
    match n {
        "information" => "Information",
        "collecte" => "Collecte de réponses",
        "mixte" => "Information et accords",
        _ => "—",
    }
}

pub fn libelle_unite(u: &str) -> &'static str {
    match u {
        "eleve_un_titulaire" => "Une réponse par élève (un des responsables)",
        "eleve_chaque_titulaire" => "Une réponse par élève et par responsable",
        "foyer" => "Une réponse par foyer",
        "personne" => "Une réponse par personne",
        "eleve_lui_meme" => "Réponse de l'élève lui-même",
        _ => "—",
    }
}

pub fn libelle_relances(r: &str) -> &'static str {
    match r {
        "j7_j3_j1" => "Relances à J-7, J-3 et J-1",
        "j3_j1" => "Relances à J-3 et J-1",
        "aucune" => "Aucune relance",
        _ => "—",
    }
}

pub fn libelle_type_question(t: &str) -> &'static str {
    match t {
        "texte_court" => "Texte court",
        "texte_long" => "Texte long",
        "choix_unique" => "Choix unique",
        "choix_multiple" => "Choix multiple",
        "liste" => "Liste déroulante",
        "oui_non" => "Oui ou non",
        "nombre" => "Nombre",
        "date" => "Date",
        "heure" => "Heure",
        "echelle" => "Échelle (nombre entier)",
        "grille" => "Grille",
        "classement" => "Classement",
        "accord" => "Accord sur un objet",
        "prise_connaissance" => "Prise de connaissance",
        "information" => "Texte affiché",
        _ => "—",
    }
}

/// Types proposés à la création (les types « accord » et refusés par le serveur n'y figurent pas).
pub const TYPES_CREABLES: [&str; 14] = [
    "texte_court",
    "texte_long",
    "choix_unique",
    "choix_multiple",
    "liste",
    "oui_non",
    "nombre",
    "date",
    "heure",
    "echelle",
    "grille",
    "classement",
    "prise_connaissance",
    "information",
];

/// Options d'une liste de choix : (valeur, libellé).
pub fn options_unites() -> Vec<(String, String)> {
    [
        "eleve_un_titulaire",
        "eleve_chaque_titulaire",
        "personne",
        "eleve_lui_meme",
    ]
    .iter()
    .map(|u| (u.to_string(), libelle_unite(u).to_string()))
    .collect()
}

pub fn options_relances() -> Vec<(String, String)> {
    ["j7_j3_j1", "j3_j1", "aucune"]
        .iter()
        .map(|r| (r.to_string(), libelle_relances(r).to_string()))
        .collect()
}

pub fn options_types() -> Vec<(String, String)> {
    TYPES_CREABLES
        .iter()
        .map(|t| (t.to_string(), libelle_type_question(t).to_string()))
        .collect()
}

pub fn type_a_options(t: &str) -> bool {
    matches!(
        t,
        "choix_unique" | "choix_multiple" | "liste" | "grille" | "classement"
    )
}

pub fn type_a_lignes(t: &str) -> bool {
    t == "grille"
}

pub fn type_numerique(t: &str) -> bool {
    matches!(t, "nombre" | "echelle")
}

/// Un type dont la réponse est une option : seul ce type peut porter une condition d'affichage.
pub fn type_a_condition(t: &str) -> bool {
    matches!(t, "choix_unique" | "choix_multiple" | "liste" | "oui_non")
}

pub fn libelle_sensibilite(s: &str) -> &'static str {
    match s {
        "C0" => "Courante",
        "C1" => "Personnelle",
        "C2" => "Sensible (direction)",
        "C3" => "Santé ou handicap",
        _ => "—",
    }
}

/// Instant UTC d'une date saisie : midi (UTC) pour l'ouverture, 23 h 59 pour l'échéance, afin que le jour affiché
/// reste le même à l'heure de Paris été comme hiver.
pub fn instant_depuis_date(saisie: &str, echeance: bool) -> Result<Option<DateTime<Utc>>, String> {
    let t = saisie.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let d = NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map_err(|_| "La date doit être au format jj/mm/aaaa.".to_string())?;
    let h = if echeance {
        NaiveTime::from_hms_opt(21, 59, 0)
    } else {
        NaiveTime::from_hms_opt(8, 0, 0)
    }
    .ok_or_else(|| "Heure invalide.".to_string())?;
    Ok(Some(Utc.from_utc_datetime(&d.and_time(h))))
}

/// Date affichée (`jj/mm/aaaa`) d'un instant, ou « — ».
pub fn date_affichee(i: Option<DateTime<Utc>>) -> String {
    i.map(|d| d.format("%d/%m/%Y").to_string())
        .unwrap_or_else(|| "—".into())
}

/// Date au format d'un champ `date` (`aaaa-mm-jj`), ou vide.
pub fn date_saisie(i: Option<DateTime<Utc>>) -> String {
    i.map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

#[derive(Clone, Debug, Default)]
pub struct SaisieFormulaire {
    pub titre: String,
    pub description: String,
    pub nature: String,
    pub unite: String,
    pub confidentialite: String,
    pub ouverture: String,
    pub echeance: String,
    pub relances: String,
}

pub fn composer_formulaire(s: &SaisieFormulaire) -> Result<NouveauFrmBody, String> {
    let titre = s.titre.trim();
    if titre.is_empty() {
        return Err("Le titre est obligatoire.".into());
    }
    let ouverture = instant_depuis_date(&s.ouverture, false)?;
    let echeance = instant_depuis_date(&s.echeance, true)?;
    if let (Some(o), Some(e)) = (ouverture, echeance) {
        if e <= o {
            return Err("L'échéance doit suivre l'ouverture.".into());
        }
    }
    let non_vide = |t: &str| Some(t.trim().to_string()).filter(|t| !t.is_empty());
    Ok(NouveauFrmBody {
        titre: titre.to_string(),
        description: non_vide(&s.description),
        nature: s.nature.clone(),
        unite: s.unite.clone(),
        confidentialite: non_vide(&s.confidentialite),
        destinataire_confidentiel_user_id: None,
        ouverture,
        echeance,
        relances: non_vide(&s.relances),
    })
}

#[derive(Clone, Debug, Default)]
pub struct SaisieQuestion {
    pub section_id: String,
    pub type_question: String,
    pub libelle: String,
    pub aide: String,
    pub obligatoire: bool,
    pub sensibilite: String,
    pub min_nombre: String,
    pub max_nombre: String,
    pub longueur_max: String,
    pub options: String,
    pub lignes: String,
}

/// Une valeur par ligne de texte, sans lignes vides ni doublons exacts.
pub fn lignes_de_texte(t: &str) -> Vec<String> {
    let mut vues = HashSet::new();
    t.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter(|l| vues.insert(l.to_string()))
        .map(str::to_string)
        .collect()
}

fn nombre_facultatif(t: &str, nom: &str) -> Result<Option<f64>, String> {
    let t = t.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .map(Some)
        .ok_or_else(|| format!("{nom} : un nombre est attendu."))
}

pub fn composer_question(s: &SaisieQuestion) -> Result<NouvelleQuestionBody, String> {
    let section_id = Uuid::parse_str(s.section_id.trim())
        .map_err(|_| "Choisissez la section de la question.".to_string())?;
    let libelle = s.libelle.trim();
    if libelle.is_empty() {
        return Err("Le libellé de la question est obligatoire.".into());
    }
    let t = s.type_question.as_str();
    if !TYPES_CREABLES.contains(&t) {
        return Err("Choisissez le type de la question.".into());
    }
    let options = if type_a_options(t) {
        lignes_de_texte(&s.options)
    } else {
        Vec::new()
    };
    if type_a_options(t) && options.len() < 2 {
        return Err("Indiquez au moins deux options, une par ligne.".into());
    }
    if options.len() > MAX_OPTIONS_SAISIE {
        return Err(format!("Au plus {MAX_OPTIONS_SAISIE} options."));
    }
    let lignes = if type_a_lignes(t) {
        lignes_de_texte(&s.lignes)
    } else {
        Vec::new()
    };
    if type_a_lignes(t) && lignes.is_empty() {
        return Err("Indiquez au moins une ligne pour la grille, une par ligne.".into());
    }
    let (min_nombre, max_nombre) = if type_numerique(t) {
        (
            nombre_facultatif(&s.min_nombre, "Minimum")?,
            nombre_facultatif(&s.max_nombre, "Maximum")?,
        )
    } else {
        (None, None)
    };
    if let (Some(a), Some(b)) = (min_nombre, max_nombre) {
        if a > b {
            return Err("Le minimum dépasse le maximum.".into());
        }
    }
    let longueur_max = match s.longueur_max.trim() {
        "" => None,
        l if matches!(t, "texte_court" | "texte_long") => Some(
            l.parse::<i32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| "Longueur maximale : un entier positif est attendu.".to_string())?,
        ),
        _ => None,
    };
    let non_vide = |t: &str| Some(t.trim().to_string()).filter(|t| !t.is_empty());
    Ok(NouvelleQuestionBody {
        section_id,
        type_question: t.to_string(),
        libelle: libelle.to_string(),
        aide: non_vide(&s.aide),
        obligatoire: s.obligatoire && t != "information",
        sensibilite: non_vide(&s.sensibilite).filter(|c| c != "C0"),
        min_nombre,
        max_nombre,
        longueur_max,
        options,
        lignes,
    })
}

/// Ce que l'écran propose selon l'état du formulaire. Le serveur reste juge (droits, auteur, seuil).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gestes {
    /// La structure se modifie (une version en brouillon existe).
    pub modifier: bool,
    pub publier: bool,
    pub retirer_validation: bool,
    pub valider: bool,
    pub nouvelle_version: bool,
    pub clore: bool,
    pub rouvrir: bool,
    pub archiver: bool,
    pub dupliquer: bool,
    pub supprimer: bool,
    /// La publication demande de qualifier le changement (« forme » ou « fond ») : une version est déjà publiée.
    pub qualifier_changement: bool,
}

pub fn gestes(f: &FrmFormulaireDto, peut_valider: bool) -> Gestes {
    let publiee = f.version_publiee.is_some();
    Gestes {
        modifier: matches!(f.statut.as_str(), "brouillon" | "publie") && f.brouillon,
        publier: matches!(f.statut.as_str(), "brouillon" | "publie") && f.brouillon,
        retirer_validation: f.statut == "soumis",
        valider: f.statut == "soumis" && peut_valider,
        nouvelle_version: f.statut == "publie" && !f.brouillon,
        clore: f.statut == "publie",
        rouvrir: f.statut == "clos",
        archiver: matches!(f.statut.as_str(), "clos" | "brouillon"),
        dupliquer: true,
        supprimer: f.statut == "brouillon" && !publiee,
        qualifier_changement: publiee,
    }
}

/// « 120 élèves visés, 8 exclus ; la publication attendra la validation d'un autre que l'auteur. »
pub fn phrase_audience(total: usize, exclus: usize, validation_requise: bool) -> String {
    let mut s = format!(
        "{total} élève{} visé{}",
        if total > 1 { "s" } else { "" },
        if total > 1 { "s" } else { "" }
    );
    if exclus > 0 {
        s.push_str(&format!(
            ", {exclus} exclu{}",
            if exclus > 1 { "s" } else { "" }
        ));
    }
    s.push('.');
    if validation_requise {
        s.push_str(" La publication attendra la validation d'une autre personne que l'auteur.");
    }
    s
}

/// Phrase décrivant le résultat d'une publication.
pub fn phrase_publication(statut: &str, version: i32, cibles: usize) -> String {
    if statut == "soumis" {
        format!(
            "Version {version} soumise à validation ({cibles} élève{} visé{}).",
            if cibles > 1 { "s" } else { "" },
            if cibles > 1 { "s" } else { "" }
        )
    } else {
        format!(
            "Version {version} publiée : {cibles} élève{} concerné{}.",
            if cibles > 1 { "s" } else { "" },
            if cibles > 1 { "s" } else { "" }
        )
    }
}

pub fn libelle_critere(mode: &str, type_critere: &str, cible: Option<&str>) -> String {
    let m = if mode == "exclure" {
        "Exclure"
    } else {
        "Inclure"
    };
    let t = match type_critere {
        "etablissement" => "tout l'établissement".to_string(),
        "niveau" => format!("le niveau {}", cible.unwrap_or("—")),
        "classe" => format!("la classe {}", cible.unwrap_or("—")),
        "groupe" => format!("le groupe {}", cible.unwrap_or("—")),
        "eleve" => "un élève".to_string(),
        _ => "—".to_string(),
    };
    format!("{m} {t}")
}

/// Questions visibles selon les options déjà choisies (même règle que le serveur : une condition ne vaut que si la question
/// dont elle dépend est elle-même visible ; `egal` exige l'option, `different` l'exclut).
pub fn questions_visibles(
    s: &FrmStructureDto,
    choix: &HashMap<Uuid, HashSet<Uuid>>,
) -> HashSet<Uuid> {
    let mut visibles = HashSet::new();
    for sec in &s.sections {
        for q in &sec.questions {
            let ok = q.conditions.iter().all(|c| {
                let choisie = visibles.contains(&c.depend_de_question_id)
                    && choix
                        .get(&c.depend_de_question_id)
                        .is_some_and(|set| set.contains(&c.option_id));
                if c.operateur == "egal" {
                    choisie
                } else {
                    !choisie
                }
            });
            if ok {
                visibles.insert(q.id);
            }
        }
    }
    visibles
}

/// Saisie brute d'une réponse, par question.
#[derive(Clone, Debug, Default)]
pub struct SaisieReponse {
    pub texte: String,
    pub options: Vec<Uuid>,
    /// Grille : `(ligne, option)`.
    pub grille: Vec<(Uuid, Uuid)>,
    /// Classement : options de la première à la dernière.
    pub classement: Vec<Uuid>,
    pub confirme: bool,
}

/// `Ok(None)` : question laissée vide (et facultative). Le serveur contrôle ensuite les bornes, les options et les conditions.
pub fn valeur_depuis_saisie(
    q: &FrmQuestionDto,
    r: &SaisieReponse,
) -> Result<Option<ValeurFrm>, String> {
    let t = q.type_question.as_str();
    if t == "information" || t == "accord" {
        return Ok(None);
    }
    let manque = || format!("« {} » : une réponse est attendue.", q.libelle);
    let mut v = ValeurFrm {
        question_id: q.id,
        ..Default::default()
    };
    let vide = match t {
        "texte_court" | "texte_long" => {
            let x = r.texte.trim();
            v.texte = Some(x.to_string());
            x.is_empty()
        }
        "nombre" | "echelle" => {
            let x = r.texte.trim().replace(',', ".");
            if !x.is_empty() {
                v.nombre = Some(
                    x.parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .ok_or_else(|| format!("« {} » : un nombre est attendu.", q.libelle))?,
                );
            }
            x.is_empty()
        }
        "date" => {
            let x = r.texte.trim();
            if !x.is_empty() {
                v.date = Some(
                    NaiveDate::parse_from_str(x, "%Y-%m-%d")
                        .map_err(|_| format!("« {} » : une date est attendue.", q.libelle))?,
                );
            }
            x.is_empty()
        }
        "heure" => {
            let x = r.texte.trim();
            if !x.is_empty() {
                v.heure = Some(
                    NaiveTime::parse_from_str(x, "%H:%M")
                        .or_else(|_| NaiveTime::parse_from_str(x, "%H:%M:%S"))
                        .map_err(|_| format!("« {} » : une heure est attendue.", q.libelle))?,
                );
            }
            x.is_empty()
        }
        "choix_unique" | "liste" | "oui_non" | "choix_multiple" => {
            v.option_ids = r.options.clone();
            r.options.is_empty()
        }
        "grille" => {
            v.grille = r
                .grille
                .iter()
                .map(|(l, o)| ReponseLigneFrm {
                    ligne_id: *l,
                    option_id: *o,
                })
                .collect();
            r.grille.is_empty()
        }
        "classement" => {
            v.classement = r.classement.clone();
            r.classement.is_empty()
        }
        "prise_connaissance" => {
            v.confirme = Some(r.confirme);
            !r.confirme
        }
        _ => return Err(format!("« {} » : type de question inconnu.", q.libelle)),
    };
    if vide {
        return if q.obligatoire {
            Err(manque())
        } else {
            Ok(None)
        };
    }
    Ok(Some(v))
}

pub fn libelle_objet_desaccord(o: &str) -> &'static str {
    match o {
        "image" => "Droit à l'image",
        "sortie" => "Sorties facultatives",
        "general" => "Désaccord général",
        _ => "Autre objet",
    }
}

pub fn libelle_source_desaccord(s: &str) -> &'static str {
    match s {
        "refus_apres_accord" => "refus après un accord",
        "declare" | "declaration" => "déclaré",
        _ => "origine enregistrée",
    }
}

/// Pièce (identifiant de document du dossier) et motif d'une levée.
pub fn composer_levee(piece: &str, motif: &str) -> Result<(Uuid, String), String> {
    let p = Uuid::parse_str(piece.trim())
        .map_err(|_| "L'identifiant de la pièce n'est pas valide.".to_string())?;
    let m = motif.trim();
    if m.is_empty() {
        return Err("Le motif de la levée est obligatoire.".into());
    }
    Ok((p, m.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::frm::{FrmConditionDto, FrmOptionDto, FrmSectionDto};

    fn formulaire(statut: &str, brouillon: bool, publiee: Option<i32>) -> FrmFormulaireDto {
        FrmFormulaireDto {
            id: Uuid::nil(),
            titre: "t".into(),
            description: None,
            nature: "collecte".into(),
            unite: "eleve_un_titulaire".into(),
            confidentialite: "nominatif".into(),
            statut: statut.into(),
            modele_code: None,
            ouverture: None,
            echeance: None,
            relances: "j7_j3_j1".into(),
            audience_nb: None,
            auteur_user_id: Uuid::nil(),
            version_publiee: publiee,
            brouillon,
            cree_le: Utc::now(),
        }
    }

    fn question(id: u128, t: &str, obligatoire: bool) -> FrmQuestionDto {
        FrmQuestionDto {
            id: Uuid::from_u128(id),
            section_id: Uuid::nil(),
            ordre: id as i32,
            type_question: t.into(),
            libelle: format!("Q{id}"),
            aide: None,
            obligatoire,
            sensibilite: "C0".into(),
            min_nombre: None,
            max_nombre: None,
            longueur_max: None,
            objet_accord_code: None,
            options: vec![],
            lignes: vec![],
            conditions: vec![],
        }
    }

    #[test]
    fn les_gestes_suivent_le_statut() {
        let g = gestes(&formulaire("brouillon", true, None), false);
        assert!(g.modifier && g.publier && g.supprimer && !g.qualifier_changement && !g.clore);
        let g = gestes(&formulaire("soumis", false, None), true);
        assert!(g.valider && g.retirer_validation && !g.modifier && !g.publier);
        assert!(!gestes(&formulaire("soumis", false, None), false).valider);
        let g = gestes(&formulaire("publie", false, Some(1)), false);
        assert!(g.nouvelle_version && g.clore && !g.modifier && !g.supprimer);
        let g = gestes(&formulaire("publie", true, Some(1)), false);
        assert!(g.modifier && g.publier && g.qualifier_changement && !g.nouvelle_version);
        let g = gestes(&formulaire("clos", false, Some(1)), false);
        assert!(g.rouvrir && g.archiver && g.dupliquer && !g.clore);
        let g = gestes(&formulaire("archive", false, Some(1)), false);
        assert!(!g.rouvrir && !g.archiver && g.dupliquer && !g.modifier);
    }

    #[test]
    fn un_brouillon_publie_ne_se_supprime_pas() {
        assert!(!gestes(&formulaire("brouillon", true, Some(1)), false).supprimer);
    }

    #[test]
    fn composer_un_formulaire_refuse_le_titre_vide_et_les_dates_inversees() {
        let mut s = SaisieFormulaire {
            nature: "collecte".into(),
            unite: "personne".into(),
            ..Default::default()
        };
        assert!(composer_formulaire(&s).is_err());
        s.titre = "Sortie".into();
        s.ouverture = "2027-03-10".into();
        s.echeance = "2027-03-01".into();
        assert!(composer_formulaire(&s).unwrap_err().contains("échéance"));
        s.echeance = "2027-03-20".into();
        let b = composer_formulaire(&s).unwrap();
        assert!(b.echeance.unwrap() > b.ouverture.unwrap());
        assert!(composer_formulaire(&SaisieFormulaire {
            echeance: "20/03/2027".into(),
            titre: "x".into(),
            ..Default::default()
        })
        .is_err());
    }

    #[test]
    fn composer_une_question_controle_les_options_et_les_bornes() {
        let sec = Uuid::from_u128(9).to_string();
        let base = SaisieQuestion {
            section_id: sec.clone(),
            type_question: "choix_unique".into(),
            libelle: "Atelier ?".into(),
            options: "Théâtre\n\n  Chorale \nThéâtre".into(),
            ..Default::default()
        };
        let q = composer_question(&base).unwrap();
        assert_eq!(q.options, vec!["Théâtre", "Chorale"]);
        let seul = SaisieQuestion {
            options: "Une".into(),
            ..base.clone()
        };
        assert!(composer_question(&seul).is_err());
        let grille = SaisieQuestion {
            type_question: "grille".into(),
            ..base.clone()
        };
        assert!(composer_question(&grille).unwrap_err().contains("ligne"));
        let nombre = SaisieQuestion {
            type_question: "nombre".into(),
            min_nombre: "10".into(),
            max_nombre: "2,5".into(),
            ..base.clone()
        };
        assert!(composer_question(&nombre).unwrap_err().contains("dépasse"));
        let sans_section = SaisieQuestion {
            section_id: String::new(),
            ..base.clone()
        };
        assert!(composer_question(&sans_section).is_err());
        let info = SaisieQuestion {
            type_question: "information".into(),
            obligatoire: true,
            ..base.clone()
        };
        assert!(!composer_question(&info).unwrap().obligatoire);
        let accord = SaisieQuestion {
            type_question: "accord".into(),
            ..base
        };
        assert!(composer_question(&accord).is_err());
    }

    #[test]
    fn la_visibilite_suit_les_conditions_et_masque_en_cascade() {
        let (oui, non) = (Uuid::from_u128(11), Uuid::from_u128(12));
        let mut q1 = question(1, "oui_non", true);
        q1.options = vec![
            FrmOptionDto {
                id: oui,
                ordre: 1,
                libelle: "Oui".into(),
            },
            FrmOptionDto {
                id: non,
                ordre: 2,
                libelle: "Non".into(),
            },
        ];
        let cond = |dep: u128, op: &str| FrmConditionDto {
            id: Uuid::nil(),
            depend_de_question_id: Uuid::from_u128(dep),
            option_id: oui,
            operateur: op.into(),
        };
        let mut q2 = question(2, "texte_court", false);
        q2.conditions = vec![cond(1, "egal")];
        let mut q3 = question(3, "texte_court", false);
        q3.conditions = vec![cond(2, "different")];
        let s = FrmStructureDto {
            formulaire_id: Uuid::nil(),
            version_id: Uuid::nil(),
            numero: 1,
            publiee: true,
            sections: vec![FrmSectionDto {
                id: Uuid::nil(),
                ordre: 1,
                titre: "s".into(),
                aide: None,
                questions: vec![q1, q2, q3],
            }],
        };
        let q = |n: u128| Uuid::from_u128(n);
        let mut choix = HashMap::new();
        let v = questions_visibles(&s, &choix);
        assert!(v.contains(&q(1)) && !v.contains(&q(2)));
        // « différent de oui » vaut aussi quand la question 2 est masquée (même règle que le serveur).
        assert!(v.contains(&q(3)));
        choix.insert(q(1), HashSet::from([oui]));
        let v = questions_visibles(&s, &choix);
        assert!(v.contains(&q(2)) && v.contains(&q(3)));
        choix.insert(q(1), HashSet::from([non]));
        let v = questions_visibles(&s, &choix);
        assert!(!v.contains(&q(2)));
    }

    #[test]
    fn valeur_vide_obligatoire_refusee_facultative_ignoree() {
        let obligatoire = question(1, "texte_court", true);
        let facultative = question(2, "texte_court", false);
        let vide = SaisieReponse::default();
        assert!(valeur_depuis_saisie(&obligatoire, &vide).is_err());
        assert_eq!(valeur_depuis_saisie(&facultative, &vide).unwrap(), None);
        let r = SaisieReponse {
            texte: "  oui  ".into(),
            ..Default::default()
        };
        let v = valeur_depuis_saisie(&obligatoire, &r).unwrap().unwrap();
        assert_eq!(v.texte.as_deref(), Some("oui"));
    }

    #[test]
    fn valeurs_typees_nombre_date_heure_et_prise_de_connaissance() {
        let r = |t: &str| SaisieReponse {
            texte: t.into(),
            ..Default::default()
        };
        let n = question(1, "nombre", true);
        assert_eq!(
            valeur_depuis_saisie(&n, &r("2,5")).unwrap().unwrap().nombre,
            Some(2.5)
        );
        assert!(valeur_depuis_saisie(&n, &r("abc")).is_err());
        let d = question(2, "date", true);
        assert!(valeur_depuis_saisie(&d, &r("2027-03-10"))
            .unwrap()
            .unwrap()
            .date
            .is_some());
        assert!(valeur_depuis_saisie(&d, &r("10/03/2027")).is_err());
        let h = question(3, "heure", true);
        assert!(valeur_depuis_saisie(&h, &r("08:30"))
            .unwrap()
            .unwrap()
            .heure
            .is_some());
        let p = question(4, "prise_connaissance", true);
        assert!(valeur_depuis_saisie(&p, &SaisieReponse::default()).is_err());
        let ok = SaisieReponse {
            confirme: true,
            ..Default::default()
        };
        assert_eq!(
            valeur_depuis_saisie(&p, &ok).unwrap().unwrap().confirme,
            Some(true)
        );
        let i = question(5, "information", true);
        assert_eq!(
            valeur_depuis_saisie(&i, &SaisieReponse::default()).unwrap(),
            None
        );
    }

    #[test]
    fn choix_et_grille_transportent_les_identifiants() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let c = question(1, "choix_multiple", true);
        let r = SaisieReponse {
            options: vec![a, b],
            ..Default::default()
        };
        assert_eq!(
            valeur_depuis_saisie(&c, &r).unwrap().unwrap().option_ids,
            vec![a, b]
        );
        let g = question(2, "grille", true);
        let r = SaisieReponse {
            grille: vec![(a, b)],
            ..Default::default()
        };
        assert_eq!(
            valeur_depuis_saisie(&g, &r).unwrap().unwrap().grille.len(),
            1
        );
    }

    #[test]
    fn phrases_d_audience_et_de_publication() {
        assert!(phrase_audience(1, 0, false).starts_with("1 élève visé."));
        let p = phrase_audience(250, 3, true);
        assert!(
            p.contains("250 élèves visés") && p.contains("3 exclus") && p.contains("validation")
        );
        assert!(phrase_publication("soumis", 2, 250).contains("soumise à validation"));
        assert!(phrase_publication("publie", 1, 1).contains("1 élève concerné"));
    }

    #[test]
    fn les_dates_saisies_restent_le_meme_jour_a_paris() {
        let i = instant_depuis_date("2027-03-20", true).unwrap().unwrap();
        assert_eq!(date_affichee(Some(i)), "20/03/2027");
        assert_eq!(date_saisie(Some(i)), "2027-03-20");
        assert_eq!(instant_depuis_date("", false).unwrap(), None);
        assert_eq!(date_affichee(None), "—");
    }

    #[test]
    fn la_levee_exige_une_piece_valide_et_un_motif() {
        let id = Uuid::from_u128(7).to_string();
        assert!(composer_levee("abc", "x").is_err());
        assert!(composer_levee(&id, "  ").is_err());
        assert_eq!(composer_levee(&format!(" {id} "), " ok ").unwrap().1, "ok");
    }
}
