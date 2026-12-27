//! Logique d'écran pure du suivi des compétences d'un élève (socle 22, lots C2 et C3a), sans Leptos ni réseau, testée en
//! natif.
//!
//! Aucune règle métier ici : qui peut positionner, la période ouverte, l'échelle de l'élève, la version en vigueur et
//! l'historique restent décidés par le serveur. L'écran met en forme, contrôle la saisie avant l'envoi avec les mêmes
//! listes fermées (`ent-types::competences_suivi`) et ne propose que ce qui est possible.

use chrono::NaiveDate;
use ent_types::competences::{EchelleDto, ElementDto, VersionDetailDto};
use ent_types::competences_suivi::{
    PositionnementDto, PositionnerDto, PropositionSyntheseDto, SyntheseDto, ValiderSyntheseDto,
    ECHELLE_SYNTHESE, MOTIFS_ANNULATION, MOTIFS_NON_EVALUABLE, STATUTS_POSITIONNEMENT,
};
use uuid::Uuid;

pub const STATUT_POSITIONNE: &str = "positionne";
pub const STATUT_NON_EVALUABLE: &str = "non_evaluable";
pub const STATUT_SYNTHESE_VALIDE: &str = "valide";

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "positionne" => "Positionné",
        "non_evalue" => "Non évalué",
        "non_evaluable" => "Non évaluable",
        "absent" => "Absent",
        "dispense" => "Dispensé",
        _ => "Statut inconnu",
    }
}

pub fn libelle_statut_synthese(statut: &str) -> &'static str {
    match statut {
        "valide" => "Validée",
        "non_evalue" => "Non évaluée",
        "non_evalue_prof_absent" => "Non évaluée (professeur absent)",
        _ => "Statut inconnu",
    }
}

pub fn libelle_motif(motif: &str) -> &'static str {
    match motif {
        "erreur_saisie" => "Erreur de saisie",
        "mauvais_eleve" => "Mauvais élève",
        "mauvais_element" => "Mauvais élément",
        "autre" => "Autre motif",
        _ => "Motif inconnu",
    }
}

/// Motif interne d'un « non évaluable » (CC-17) : lu par le personnel seulement.
pub fn libelle_motif_non_evaluable(motif: &str) -> &'static str {
    match motif {
        "allophone_premiere_annee" => "Élève allophone, première année en France",
        "adaptation_dispositif" => "Adaptation liée à un dispositif",
        "autre" => "Autre motif",
        _ => "Motif inconnu",
    }
}

pub fn options_motifs_non_evaluable() -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir un motif…".to_string())];
    v.extend(
        MOTIFS_NON_EVALUABLE
            .iter()
            .map(|m| ((*m).to_string(), libelle_motif_non_evaluable(m).to_string())),
    );
    v
}

pub fn libelle_source(source: &str) -> &'static str {
    match source {
        "observation" => "Observation",
        "evaluation" => "Évaluation",
        "import" => "Import",
        "reprise" => "Reprise",
        "pfmp" => "Période en entreprise",
        _ => "Autre source",
    }
}

/// Statuts proposés à la saisie : la liste fermée du serveur, sans « absent » ni « dispensé » (R-C5).
pub fn options_statuts() -> Vec<(String, String)> {
    STATUTS_POSITIONNEMENT
        .iter()
        .map(|s| ((*s).to_string(), libelle_statut(s).to_string()))
        .collect()
}

pub fn options_motifs() -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir un motif…".to_string())];
    v.extend(
        MOTIFS_ANNULATION
            .iter()
            .map(|m| ((*m).to_string(), libelle_motif(m).to_string())),
    );
    v
}

/// Niveaux d'une échelle, du plus haut au plus bas rang tel que le serveur les donne (ordre du `rang`).
pub fn options_niveaux(echelle: &EchelleDto) -> Vec<(String, String)> {
    let mut n: Vec<_> = echelle.niveaux.iter().collect();
    n.sort_by_key(|x| x.rang);
    let mut v = vec![(String::new(), "Choisir un niveau…".to_string())];
    v.extend(n.into_iter().map(|x| (x.code.clone(), x.libelle.clone())));
    v
}

/// Échelle qui sert aux synthèses (quatre niveaux de maîtrise), si le référentiel national la donne.
pub fn echelle_synthese(echelles: &[EchelleDto]) -> Option<&EchelleDto> {
    echelles.iter().find(|e| e.code == ECHELLE_SYNTHESE)
}

/// Échelle sur laquelle un élément se positionne : celle qu'il impose (CECRL, LSL, acquis), sinon celle de l'année du
/// niveau de l'élève (le professeur choisit alors, le serveur refuse un niveau d'une autre échelle).
pub fn echelle_imposee<'a>(
    echelles: &'a [EchelleDto],
    propre: Option<&str>,
) -> Option<&'a EchelleDto> {
    let code = propre?;
    echelles.iter().find(|e| e.code == code)
}

/// Phrase d'aide sous le choix du niveau : dit d'où vient l'échelle.
pub fn aide_echelle(propre: Option<&EchelleDto>) -> String {
    match propre {
        Some(e) => format!(
            "Cet élément se positionne sur l'échelle « {} » : le référentiel l'impose.",
            e.libelle
        ),
        None => "Cet élément suit l'échelle choisie par l'établissement pour le niveau de l'élève ; le serveur refuse un niveau d'une autre échelle.".to_string(),
    }
}

pub fn options_echelles(echelles: &[EchelleDto]) -> Vec<(String, String)> {
    echelles
        .iter()
        .map(|e| (e.code.clone(), e.libelle.clone()))
        .collect()
}

/// Libellé d'un niveau à partir de son code, dans les échelles connues ; à défaut le code lui-même (jamais vide).
pub fn libelle_niveau(echelles: &[EchelleDto], code: &str) -> String {
    echelles
        .iter()
        .flat_map(|e| e.niveaux.iter())
        .find(|n| n.code == code)
        .map(|n| n.libelle.clone())
        .unwrap_or_else(|| code.to_string())
}

/// Éléments qu'on peut positionner dans une version : publiée, élément non retiré, jamais un simple bloc (le serveur
/// refuse un bloc). Triés par ordre puis code. Une version qui n'est pas en vigueur ne propose rien.
pub fn elements_positionnables(v: &VersionDetailDto) -> Vec<&ElementDto> {
    if v.version.etat != "publiee" {
        return vec![];
    }
    let mut l: Vec<&ElementDto> = v
        .elements
        .iter()
        .filter(|e| e.retire_le.is_none() && e.nature != "bloc")
        .collect();
    l.sort_by(|a, b| (a.ordre, &a.code).cmp(&(b.ordre, &b.code)));
    l
}

pub fn options_elements(elements: &[&ElementDto]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir un élément…".to_string())];
    v.extend(elements.iter().map(|e| {
        (
            e.id.to_string(),
            format!("{} — {}", e.code, e.libelle_officiel),
        )
    }));
    v
}

/// Erreurs de saisie d'un positionnement, par champ.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErreursPositionnement {
    pub element: Option<String>,
    pub statut: Option<String>,
    pub niveau: Option<String>,
    pub motif: Option<String>,
    pub date: Option<String>,
}

impl ErreursPositionnement {
    pub fn est_vide(&self) -> bool {
        self.element.is_none()
            && self.statut.is_none()
            && self.niveau.is_none()
            && self.motif.is_none()
            && self.date.is_none()
    }
}

/// Contrôle local avant l'envoi (mêmes règles que le serveur, qui revérifie tout) : un élément choisi, un statut de la
/// liste fermée, un niveau si et seulement si « positionné », un motif interne si et seulement si « non évaluable »
/// (CC-17), une date valide et jamais dans le futur.
pub fn verifier_positionnement(
    eleve: Uuid,
    element: &str,
    statut: &str,
    niveau: &str,
    motif: &str,
    date: &str,
    aujourdhui: NaiveDate,
) -> Result<PositionnerDto, Box<ErreursPositionnement>> {
    let mut e = ErreursPositionnement::default();
    let element_id = match Uuid::parse_str(element.trim()) {
        Ok(id) => Some(id),
        Err(_) => {
            e.element = Some("Choisissez l'élément à positionner.".into());
            None
        }
    };
    if !STATUTS_POSITIONNEMENT.contains(&statut) {
        e.statut = Some("Choisissez un statut de la liste.".into());
    }
    let niveau = niveau.trim();
    if statut == STATUT_POSITIONNE && niveau.is_empty() {
        e.niveau = Some("Choisissez un niveau : un élève positionné a toujours un niveau.".into());
    }
    if statut != STATUT_POSITIONNE && !niveau.is_empty() {
        e.niveau = Some("Un statut « non évalué » ou « non évaluable » n'a pas de niveau.".into());
    }
    let motif = motif.trim();
    if statut == STATUT_NON_EVALUABLE {
        if !MOTIFS_NON_EVALUABLE.contains(&motif) {
            e.motif = Some(
                "Choisissez le motif : un « non évaluable » en a toujours un (il reste interne à l'équipe)."
                    .into(),
            );
        }
    } else if !motif.is_empty() {
        e.motif = Some("Seul un « non évaluable » a un motif.".into());
    }
    let date = date.trim();
    let date = if date.is_empty() {
        None
    } else {
        match NaiveDate::parse_from_str(date, "%Y-%m-%d") {
            Ok(d) if d > aujourdhui => {
                e.date = Some("Un positionnement n'est pas daté dans le futur.".into());
                None
            }
            Ok(d) => Some(d),
            Err(_) => {
                e.date = Some("Date invalide.".into());
                None
            }
        }
    };
    match (e.est_vide(), element_id) {
        (true, Some(element_id)) => Ok(PositionnerDto {
            eleve_id: eleve,
            element_id,
            date,
            statut: statut.to_string(),
            niveau: (!niveau.is_empty()).then(|| niveau.to_string()),
            motif: (statut == STATUT_NON_EVALUABLE).then(|| motif.to_string()),
        }),
        _ => Err(Box::new(e)),
    }
}

/// Positionnement encore valable : non annulé.
pub fn est_actif(p: &PositionnementDto) -> bool {
    p.annule_le.is_none()
}

/// Un positionnement ne s'annule qu'une fois ; l'écran propose le geste seulement sur un positionnement actif.
pub fn peut_annuler(p: &PositionnementDto) -> bool {
    est_actif(p)
}

/// Phrase complète lue par un lecteur d'écran : « Compétence C1, positionné : maîtrise satisfaisante, le 3 décembre… ».
pub fn phrase_positionnement(p: &PositionnementDto, echelles: &[EchelleDto]) -> String {
    let etat = match p.niveau_code.as_deref() {
        Some(code) => {
            let n = p
                .niveau_libelle
                .clone()
                .unwrap_or_else(|| libelle_niveau(echelles, code));
            format!("{} : {n}", libelle_statut(&p.statut).to_lowercase())
        }
        None => libelle_statut(&p.statut).to_lowercase(),
    };
    let mut s = format!(
        "{}, {etat}, le {}",
        p.element_libelle,
        p.date.format("%d/%m/%Y")
    );
    if let Some(m) = p.motif_non_evaluable.as_deref() {
        s.push_str(&format!(
            ", motif interne : {}",
            libelle_motif_non_evaluable(m).to_lowercase()
        ));
    }
    if p.annule_le.is_some() {
        s.push_str(", annulé");
    }
    if p.element_retire {
        s.push_str(", élément retiré du référentiel");
    }
    s
}

/// Positionnements classés : les actifs d'abord (du plus récent au plus ancien), les annulés ensuite ; rien n'est caché.
pub fn classer(mut l: Vec<PositionnementDto>) -> Vec<PositionnementDto> {
    l.sort_by(|a, b| {
        (
            a.annule_le.is_some(),
            std::cmp::Reverse(a.date),
            &a.element_code,
        )
            .cmp(&(
                b.annule_le.is_some(),
                std::cmp::Reverse(b.date),
                &b.element_code,
            ))
    });
    l
}

/// Décompte « 3 actifs, 1 annulé » affiché au-dessus du tableau.
pub fn decompte(l: &[PositionnementDto]) -> String {
    let actifs = l.iter().filter(|p| est_actif(p)).count();
    let annules = l.len() - actifs;
    let actifs_txt = if actifs > 1 {
        format!("{actifs} positionnements actifs")
    } else {
        format!("{actifs} positionnement actif")
    };
    match annules {
        0 => actifs_txt,
        1 => format!("{actifs_txt}, 1 annulé"),
        n => format!("{actifs_txt}, {n} annulés"),
    }
}

/// Vue de la famille et de l'élève : seulement ce que le serveur a publié (R-C6), sans les annulés, **le plus récent par
/// élément** (jour puis version), regroupé par composante puis code. Rien n'est recalculé ni converti en note.
pub fn lignes_famille(l: Vec<PositionnementDto>) -> Vec<PositionnementDto> {
    use std::collections::HashMap;
    let mut derniers: HashMap<Uuid, PositionnementDto> = HashMap::new();
    for p in l.into_iter().filter(est_actif) {
        match derniers.get(&p.element_id) {
            Some(x) if (x.date, x.version) >= (p.date, p.version) => {}
            _ => {
                derniers.insert(p.element_id, p);
            }
        }
    }
    let mut v: Vec<_> = derniers.into_values().collect();
    v.sort_by(|a, b| {
        (a.composante.clone().unwrap_or_default(), &a.element_code)
            .cmp(&(b.composante.clone().unwrap_or_default(), &b.element_code))
    });
    v
}

/// Phrase de la famille, en mots (R-C7) : jamais un code, jamais « statut inconnu » sans le dire.
pub fn phrase_famille(p: &PositionnementDto, echelles: &[EchelleDto]) -> String {
    let etat = match p.niveau_code.as_deref() {
        Some(c) => p
            .niveau_libelle
            .clone()
            .unwrap_or_else(|| libelle_niveau(echelles, c)),
        None => libelle_statut(&p.statut).to_string(),
    };
    format!(
        "{} : {etat} (le {})",
        p.element_libelle,
        p.date.format("%d/%m/%Y")
    )
}

/// Erreurs de saisie d'une synthèse, par champ.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErreursSynthese {
    pub matiere: Option<String>,
    pub periode: Option<String>,
    pub niveau: Option<String>,
    pub statut: Option<String>,
}

impl ErreursSynthese {
    pub fn est_vide(&self) -> bool {
        self.matiere.is_none()
            && self.periode.is_none()
            && self.niveau.is_none()
            && self.statut.is_none()
    }
}

/// Statuts qu'un professeur pose : « validée » (avec niveau) ou « non évaluée » ; « professeur absent » est un geste
/// de la direction et n'est pas proposé ici.
pub const STATUTS_SYNTHESE_SAISIE: [&str; 2] = ["valide", "non_evalue"];

pub fn options_statuts_synthese() -> Vec<(String, String)> {
    STATUTS_SYNTHESE_SAISIE
        .iter()
        .map(|s| ((*s).to_string(), libelle_statut_synthese(s).to_string()))
        .collect()
}

pub fn verifier_synthese(
    eleve: Uuid,
    matiere: &str,
    periode: &str,
    statut: &str,
    niveau: &str,
) -> Result<ValiderSyntheseDto, Box<ErreursSynthese>> {
    let mut e = ErreursSynthese::default();
    let matiere_id = Uuid::parse_str(matiere.trim()).ok();
    if matiere_id.is_none() {
        e.matiere = Some("Choisissez la matière.".into());
    }
    let periode_id = Uuid::parse_str(periode.trim()).ok();
    if periode_id.is_none() {
        e.periode = Some("Choisissez la période.".into());
    }
    if !STATUTS_SYNTHESE_SAISIE.contains(&statut) {
        e.statut = Some("Choisissez « validée » ou « non évaluée ».".into());
    }
    let niveau = niveau.trim();
    if statut == STATUT_SYNTHESE_VALIDE && niveau.is_empty() {
        e.niveau = Some("Choisissez un niveau : une synthèse validée a toujours un niveau.".into());
    }
    if statut != STATUT_SYNTHESE_VALIDE && !niveau.is_empty() {
        e.niveau = Some("Une synthèse non évaluée n'a pas de niveau.".into());
    }
    match (e.est_vide(), matiere_id, periode_id) {
        (true, Some(matiere_id), Some(periode_id)) => Ok(ValiderSyntheseDto {
            eleve_id: eleve,
            matiere_id,
            periode_id,
            statut: statut.to_string(),
            niveau: (!niveau.is_empty()).then(|| niveau.to_string()),
        }),
        _ => Err(Box::new(e)),
    }
}

/// Phrase d'une proposition : ce qui est proposé, ou pourquoi rien ne l'est ; l'explication du serveur suit toujours.
pub fn phrase_proposition(p: &PropositionSyntheseDto, echelles: &[EchelleDto]) -> String {
    match p.niveau_code.as_deref() {
        Some(code) => format!(
            "Niveau proposé : {}. {}",
            libelle_niveau(echelles, code),
            p.explication
        ),
        None => format!("Aucun niveau proposé. {}", p.explication),
    }
}

/// Le niveau proposé, pour pré-remplir le choix (jamais appliqué sans geste du professeur).
pub fn niveau_propose(p: &PropositionSyntheseDto) -> Option<String> {
    p.niveau_code.clone()
}

/// Phrase d'une synthèse enregistrée, avec le contrôle de cohérence (non bloquant) du serveur.
pub fn phrase_synthese(s: &SyntheseDto, echelles: &[EchelleDto]) -> String {
    let base = match s.niveau_code.as_deref() {
        Some(c) => format!(
            "{} : {}",
            libelle_statut_synthese(&s.statut),
            libelle_niveau(echelles, c)
        ),
        None => libelle_statut_synthese(&s.statut).to_string(),
    };
    if s.different_de_la_proposition {
        format!("{base} (différente de la proposition calculée)")
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use ent_types::competences::{NiveauEchelleDto, VersionDto};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn jour(j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, j).unwrap()
    }

    fn echelle(code: &str, niveaux: &[(i16, &str, &str)]) -> EchelleDto {
        EchelleDto {
            code: code.into(),
            libelle: format!("Échelle {code}"),
            modifiable: false,
            niveaux: niveaux
                .iter()
                .map(|(rang, c, l)| NiveauEchelleDto {
                    rang: *rang,
                    code: (*c).into(),
                    libelle: (*l).into(),
                    equivalent_maitrise: None,
                })
                .collect(),
        }
    }

    fn maitrise() -> EchelleDto {
        echelle(
            "maitrise",
            &[
                (3, "satisfaisante", "Maîtrise satisfaisante"),
                (1, "insuffisante", "Maîtrise insuffisante"),
                (2, "fragile", "Maîtrise fragile"),
                (4, "tres_bonne", "Très bonne maîtrise"),
            ],
        )
    }

    fn element(n: u128, nature: &str, ordre: i32, retire: bool) -> ElementDto {
        ElementDto {
            id: id(n),
            parent_id: None,
            nature: nature.into(),
            code: format!("E{n}"),
            libelle_officiel: format!("Élément {n}"),
            libelle_famille: None,
            composante: None,
            adapte: false,
            ordre,
            retire_le: retire.then(|| Utc.with_ymd_and_hms(2026, 11, 1, 8, 0, 0).unwrap()),
            niveaux: vec![],
        }
    }

    fn version(etat: &str, elements: Vec<ElementDto>) -> VersionDetailDto {
        VersionDetailDto {
            peut_adapter: false,
            referentiel_id: id(1),
            version: VersionDto {
                id: id(2),
                numero: 1,
                etat: etat.into(),
                valable_du: None,
                valable_au: None,
                publie_le: None,
                nb_elements: elements.len() as i64,
            },
            elements,
        }
    }

    fn pos(n: u128, statut: &str, niveau: Option<&str>, j: u32, annule: bool) -> PositionnementDto {
        PositionnementDto {
            id: id(n),
            eleve_id: id(9),
            element_id: id(n + 100),
            element_code: format!("E{n}"),
            element_libelle: format!("Élément {n}"),
            composante: None,
            date: jour(j),
            statut: statut.into(),
            niveau_code: niveau.map(str::to_string),
            niveau_libelle: None,
            echelle_code: None,
            motif_non_evaluable: None,
            source: "observation".into(),
            version: 1,
            auteur_user_id: Some(id(7)),
            publie: false,
            annule_le: annule.then(|| Utc.with_ymd_and_hms(2026, 12, 5, 9, 0, 0).unwrap()),
            element_retire: false,
        }
    }

    #[test]
    fn la_saisie_ne_propose_ni_absent_ni_dispense() {
        let codes: Vec<String> = options_statuts().into_iter().map(|(c, _)| c).collect();
        assert_eq!(codes, ["positionne", "non_evalue", "non_evaluable"]);
        assert!(!codes.iter().any(|c| c == "absent" || c == "dispense"));
    }

    #[test]
    fn tous_les_libelles_couvrent_les_listes_fermees() {
        for s in STATUTS_POSITIONNEMENT {
            assert_ne!(libelle_statut(s), "Statut inconnu", "{s}");
        }
        for m in MOTIFS_ANNULATION {
            assert_ne!(libelle_motif(m), "Motif inconnu", "{m}");
        }
        for s in ent_types::competences_suivi::STATUTS_SYNTHESE {
            assert_ne!(libelle_statut_synthese(s), "Statut inconnu", "{s}");
        }
    }

    #[test]
    fn les_niveaux_sont_proposes_dans_l_ordre_du_rang() {
        let o = options_niveaux(&maitrise());
        let codes: Vec<&str> = o.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(
            codes,
            ["", "insuffisante", "fragile", "satisfaisante", "tres_bonne"]
        );
    }

    #[test]
    fn seuls_les_elements_publies_non_retires_et_non_blocs_se_positionnent() {
        let v = version(
            "publiee",
            vec![
                element(3, "item", 2, false),
                element(1, "bloc", 0, false),
                element(2, "competence", 1, false),
                element(4, "item", 3, true),
            ],
        );
        let ids: Vec<Uuid> = elements_positionnables(&v).iter().map(|e| e.id).collect();
        assert_eq!(ids, [id(2), id(3)]);
        let brouillon = version("brouillon", vec![element(5, "item", 1, false)]);
        assert!(elements_positionnables(&brouillon).is_empty());
        let retiree = version("retiree", vec![element(6, "item", 1, false)]);
        assert!(elements_positionnables(&retiree).is_empty());
    }

    #[test]
    fn un_eleve_positionne_a_toujours_un_niveau() {
        let e = verifier_positionnement(
            id(9),
            &id(5).to_string(),
            "positionne",
            "",
            "",
            "",
            jour(10),
        )
        .unwrap_err();
        assert!(e.niveau.is_some());
        let ok = verifier_positionnement(
            id(9),
            &id(5).to_string(),
            "positionne",
            "satisfaisante",
            "",
            "",
            jour(10),
        )
        .unwrap();
        assert_eq!(ok.niveau.as_deref(), Some("satisfaisante"));
        assert_eq!(ok.date, None);
    }

    #[test]
    fn un_statut_sans_niveau_refuse_un_niveau() {
        for (s, motif) in [("non_evalue", ""), ("non_evaluable", "autre")] {
            let e = verifier_positionnement(
                id(9),
                &id(5).to_string(),
                s,
                "fragile",
                motif,
                "",
                jour(10),
            )
            .unwrap_err();
            assert!(e.niveau.is_some(), "{s}");
            let ok = verifier_positionnement(id(9), &id(5).to_string(), s, "", motif, "", jour(10))
                .unwrap();
            assert_eq!(ok.niveau, None);
        }
    }

    #[test]
    fn un_non_evaluable_a_toujours_un_motif_interne() {
        let id5 = id(5).to_string();
        let e = verifier_positionnement(id(9), &id5, "non_evaluable", "", "", "", jour(10))
            .unwrap_err();
        assert!(e.motif.is_some());
        let e = verifier_positionnement(id(9), &id5, "non_evaluable", "", "inconnu", "", jour(10))
            .unwrap_err();
        assert!(e.motif.is_some());
        let ok = verifier_positionnement(
            id(9),
            &id5,
            "non_evaluable",
            "",
            "allophone_premiere_annee",
            "",
            jour(10),
        )
        .unwrap();
        assert_eq!(ok.motif.as_deref(), Some("allophone_premiere_annee"));
    }

    #[test]
    fn un_motif_hors_non_evaluable_est_refuse() {
        let id5 = id(5).to_string();
        for (s, n) in [("positionne", "fragile"), ("non_evalue", "")] {
            let e = verifier_positionnement(id(9), &id5, s, n, "autre", "", jour(10)).unwrap_err();
            assert!(e.motif.is_some(), "{s}");
        }
    }

    #[test]
    fn l_echelle_imposee_par_l_element_prime_sur_celle_de_la_classe() {
        let cecrl = echelle("cecrl", &[(2, "a1", "A1"), (3, "a2", "A2")]);
        let echelles = vec![maitrise(), cecrl];
        assert_eq!(
            echelle_imposee(&echelles, Some("cecrl")).map(|e| e.code.as_str()),
            Some("cecrl")
        );
        assert!(echelle_imposee(&echelles, None).is_none());
        assert!(echelle_imposee(&echelles, Some("lsl")).is_none());
        assert!(aide_echelle(echelle_imposee(&echelles, Some("cecrl"))).contains("impose"));
    }

    #[test]
    fn le_motif_interne_est_lu_du_personnel_jamais_de_la_famille() {
        let mut p = pos(1, "non_evaluable", None, 3, false);
        p.motif_non_evaluable = Some("allophone_premiere_annee".into());
        let echelles = vec![maitrise()];
        assert!(phrase_positionnement(&p, &echelles).contains("motif interne : élève allophone"));
        let famille = phrase_famille(&p, &echelles);
        assert!(!famille.to_lowercase().contains("allophone"));
        assert!(!famille.contains("motif"));
        assert_eq!(libelle_motif_non_evaluable("autre"), "Autre motif");
        assert_eq!(options_motifs_non_evaluable().len(), 4);
    }

    #[test]
    fn absent_et_dispense_sont_refuses_a_la_saisie() {
        for s in ["absent", "dispense", "", "autre"] {
            let e = verifier_positionnement(id(9), &id(5).to_string(), s, "", "", "", jour(10))
                .unwrap_err();
            assert!(e.statut.is_some(), "{s}");
        }
    }

    #[test]
    fn la_date_n_est_ni_invalide_ni_future() {
        let e = verifier_positionnement(
            id(9),
            &id(5).to_string(),
            "non_evalue",
            "",
            "",
            "2026-12-11",
            jour(10),
        )
        .unwrap_err();
        assert_eq!(
            e.date.as_deref(),
            Some("Un positionnement n'est pas daté dans le futur.")
        );
        let e = verifier_positionnement(
            id(9),
            &id(5).to_string(),
            "non_evalue",
            "",
            "",
            "hier",
            jour(10),
        )
        .unwrap_err();
        assert_eq!(e.date.as_deref(), Some("Date invalide."));
        let ok = verifier_positionnement(
            id(9),
            &id(5).to_string(),
            "non_evalue",
            "",
            "",
            "2026-12-10",
            jour(10),
        )
        .unwrap();
        assert_eq!(ok.date, Some(jour(10)));
    }

    #[test]
    fn un_element_est_obligatoire() {
        let e = verifier_positionnement(id(9), "", "non_evalue", "", "", "", jour(10)).unwrap_err();
        assert!(e.element.is_some());
    }

    #[test]
    fn les_positionnements_actifs_passent_avant_les_annules() {
        let l = classer(vec![
            pos(1, "positionne", Some("fragile"), 9, true),
            pos(2, "positionne", Some("fragile"), 3, false),
            pos(3, "non_evalue", None, 8, false),
        ]);
        let ids: Vec<Uuid> = l.iter().map(|p| p.id).collect();
        assert_eq!(ids, [id(3), id(2), id(1)]);
        assert_eq!(decompte(&l), "2 positionnements actifs, 1 annulé");
        assert_eq!(decompte(&l[..1]), "1 positionnement actif");
    }

    #[test]
    fn un_positionnement_annule_ne_s_annule_pas_deux_fois() {
        assert!(peut_annuler(&pos(
            1,
            "positionne",
            Some("fragile"),
            3,
            false
        )));
        assert!(!peut_annuler(&pos(
            1,
            "positionne",
            Some("fragile"),
            3,
            true
        )));
    }

    #[test]
    fn la_phrase_dit_tout_sans_la_couleur() {
        let e = [maitrise()];
        let mut p = pos(1, "positionne", Some("fragile"), 3, true);
        p.element_retire = true;
        let s = phrase_positionnement(&p, &e);
        assert!(s.contains("positionné : Maîtrise fragile"), "{s}");
        assert!(s.contains("le 03/12/2026"), "{s}");
        assert!(s.contains("annulé"), "{s}");
        assert!(s.contains("élément retiré du référentiel"), "{s}");
        let s = phrase_positionnement(&pos(2, "non_evaluable", None, 4, false), &e);
        assert!(s.contains("non évaluable"), "{s}");
    }

    #[test]
    fn un_niveau_inconnu_reste_lisible() {
        assert_eq!(libelle_niveau(&[maitrise()], "fragile"), "Maîtrise fragile");
        assert_eq!(libelle_niveau(&[maitrise()], "x_inconnu"), "x_inconnu");
    }

    #[test]
    fn la_synthese_n_est_pas_saisie_sans_matiere_ni_periode() {
        let e = verifier_synthese(id(9), "", "", "valide", "").unwrap_err();
        assert!(e.matiere.is_some() && e.periode.is_some() && e.niveau.is_some());
        let ok = verifier_synthese(
            id(9),
            &id(1).to_string(),
            &id(2).to_string(),
            "valide",
            "satisfaisante",
        )
        .unwrap();
        assert_eq!(ok.niveau.as_deref(), Some("satisfaisante"));
    }

    #[test]
    fn la_synthese_non_evaluee_n_a_pas_de_niveau_et_le_geste_de_la_direction_n_est_pas_propose() {
        let (m, p) = (id(1).to_string(), id(2).to_string());
        assert!(verifier_synthese(id(9), &m, &p, "non_evalue", "fragile").is_err());
        assert!(verifier_synthese(id(9), &m, &p, "non_evalue", "").is_ok());
        let e = verifier_synthese(id(9), &m, &p, "non_evalue_prof_absent", "").unwrap_err();
        assert!(e.statut.is_some());
        let codes: Vec<String> = options_statuts_synthese()
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        assert_eq!(codes, ["valide", "non_evalue"]);
    }

    #[test]
    fn la_proposition_est_dite_avec_son_explication() {
        let e = [maitrise()];
        let avec = PropositionSyntheseDto {
            rang: Some(3),
            niveau_code: Some("satisfaisante".into()),
            nb_elements: 3,
            nb_positionnements: 5,
            methode: "plus_recent".into(),
            explication: "3 éléments, 5 positionnements.".into(),
        };
        assert_eq!(
            phrase_proposition(&avec, &e),
            "Niveau proposé : Maîtrise satisfaisante. 3 éléments, 5 positionnements."
        );
        assert_eq!(niveau_propose(&avec).as_deref(), Some("satisfaisante"));
        let sans = PropositionSyntheseDto {
            rang: None,
            niveau_code: None,
            nb_elements: 1,
            nb_positionnements: 1,
            methode: "plus_recent".into(),
            explication: "Pas assez d'éléments.".into(),
        };
        assert_eq!(
            phrase_proposition(&sans, &e),
            "Aucun niveau proposé. Pas assez d'éléments."
        );
        assert_eq!(niveau_propose(&sans), None);
    }

    #[test]
    fn l_ecart_a_la_proposition_est_dit() {
        let e = [maitrise()];
        let mut s = SyntheseDto {
            id: id(1),
            eleve_id: id(9),
            matiere_id: id(2),
            periode_id: id(3),
            statut: "valide".into(),
            niveau_code: Some("fragile".into()),
            proposition_rang: Some(3),
            different_de_la_proposition: true,
            version: 2,
            auteur_user_id: id(7),
            modifie_le: Utc.with_ymd_and_hms(2026, 12, 5, 9, 0, 0).unwrap(),
        };
        assert_eq!(
            phrase_synthese(&s, &e),
            "Validée : Maîtrise fragile (différente de la proposition calculée)"
        );
        s.different_de_la_proposition = false;
        s.statut = "non_evalue".into();
        s.niveau_code = None;
        assert_eq!(phrase_synthese(&s, &e), "Non évaluée");
    }

    #[test]
    fn l_echelle_des_syntheses_est_la_maitrise() {
        let e = vec![echelle("atteinte", &[(1, "a", "A")]), maitrise()];
        assert_eq!(
            echelle_synthese(&e).map(|x| x.code.as_str()),
            Some("maitrise")
        );
        assert!(echelle_synthese(&e[..1]).is_none());
    }

    #[test]
    fn la_famille_voit_le_plus_recent_par_element_sans_les_annules() {
        let mut a1 = pos(1, "positionne", Some("fragile"), 3, false);
        a1.element_id = id(50);
        let mut a2 = pos(2, "positionne", Some("satisfaisante"), 9, false);
        a2.element_id = id(50);
        let mut annule = pos(3, "positionne", Some("tres_bonne"), 11, true);
        annule.element_id = id(50);
        let mut b = pos(4, "non_evalue", None, 5, false);
        b.element_id = id(51);
        let v = lignes_famille(vec![a1, annule, b, a2]);
        let ids: Vec<Uuid> = v.iter().map(|p| p.id).collect();
        assert_eq!(ids, [id(2), id(4)]);
        let e = [maitrise()];
        assert_eq!(
            phrase_famille(&v[0], &e),
            "Élément 2 : Maîtrise satisfaisante (le 09/12/2026)"
        );
        assert_eq!(
            phrase_famille(&v[1], &e),
            "Élément 4 : Non évalué (le 05/12/2026)"
        );
    }
}
