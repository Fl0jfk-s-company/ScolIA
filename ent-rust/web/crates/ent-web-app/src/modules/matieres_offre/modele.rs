//! Logique d'écran pure des matières et de l'offre d'enseignements (sans Leptos ni réseau), testée en natif.
//! Le serveur décide de tout (droits, unicité du code, validations, effet d'une fermeture) ; ces fonctions
//! préparent libellés, saisies et filtres, et reprennent les bornes du serveur pour guider la saisie.

use chrono::NaiveDate;
use ent_types::structure_offre::{
    ApercuFermetureDto, FermetureOffreDto, MatiereDto, MatiereModifDto, MatiereSaisieDto, OffreDto,
};
use ent_web_ui::TonEtat;

/// Erreur de champ : identifiant du champ et message.
pub type ErreurChamp = (&'static str, String);

pub const LONGUEUR_CODE: usize = 40;
pub const LONGUEUR_LIBELLE: usize = 120;
pub const LONGUEUR_COURT: usize = 20;
pub const LONGUEUR_FAMILLE: usize = 60;
pub const LONGUEUR_CODE_NATIONAL: usize = 20;
pub const LONGUEUR_MOTIF: usize = 300;

/// Valeurs fermées du serveur (`ent-db::structure_offre::MODALITES`), avec leur libellé.
pub const MODALITES: [(&str, &str); 10] = [
    ("commun", "Enseignement commun"),
    ("langue_1", "Langue vivante 1"),
    ("langue_2", "Langue vivante 2"),
    ("langue_3", "Langue vivante 3"),
    ("option_obligatoire", "Option obligatoire"),
    ("option_facultative", "Option facultative"),
    ("specialite", "Spécialité"),
    ("dispositif", "Dispositif"),
    ("accompagnement", "Accompagnement"),
    ("autre", "Autre"),
];

pub const ADMISSIONS: [(&str, &str); 4] = [
    ("libre", "Libre"),
    ("sur_avis", "Sur avis"),
    ("sur_test", "Sur test"),
    ("sur_dossier", "Sur dossier"),
];

pub const PUBLICS: [(&str, &str); 2] = [("classe", "Classe entière"), ("groupe", "Groupe")];

fn libelle_de(
    liste: &[(&'static str, &'static str)],
    code: &str,
    defaut: &'static str,
) -> &'static str {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or(defaut)
}

pub fn libelle_modalite(code: &str) -> &'static str {
    libelle_de(&MODALITES, code, "Modalité inconnue")
}

pub fn libelle_admission(code: &str) -> &'static str {
    libelle_de(&ADMISSIONS, code, "Admission inconnue")
}

pub fn libelle_public(code: &str) -> &'static str {
    libelle_de(&PUBLICS, code, "Public inconnu")
}

/// Sections de l'écran (valeur du contrôle segmenté).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Matieres,
    Offre,
}

impl Section {
    pub fn code(self) -> &'static str {
        match self {
            Section::Matieres => "matieres",
            Section::Offre => "offre",
        }
    }

    /// Une valeur inconnue retombe sur les matières.
    pub fn depuis_code(c: &str) -> Self {
        if c == "offre" {
            Section::Offre
        } else {
            Section::Matieres
        }
    }
}

// ───── Matières ─────

/// Saisie brute du formulaire d'une matière.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieFormMatiere {
    pub code: String,
    pub libelle: String,
    pub libelle_court: String,
    pub couleur: String,
    pub famille: String,
    pub code_national: String,
}

impl SaisieFormMatiere {
    pub fn depuis(m: &MatiereDto) -> Self {
        Self {
            code: m.code.clone(),
            libelle: m.libelle.clone(),
            libelle_court: m.libelle_court.clone().unwrap_or_default(),
            couleur: m.couleur.clone().unwrap_or_default(),
            famille: m.famille.clone().unwrap_or_default(),
            code_national: m.code_national.clone().unwrap_or_default(),
        }
    }
}

fn vide_en_none(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn trop_long(s: &str, max: usize) -> bool {
    s.trim().chars().count() > max
}

/// Un code : lettres, chiffres, « _ », « - », « . » (le serveur le met en majuscules).
pub fn code_valide(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty()
        && t.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// `#RRGGBB` ou vide.
pub fn couleur_valide(s: &str) -> bool {
    let t = s.trim();
    t.is_empty()
        || (t.len() == 7 && t.starts_with('#') && t[1..].chars().all(|c| c.is_ascii_hexdigit()))
}

fn controler_champs(s: &SaisieFormMatiere, avec_code: bool) -> Vec<ErreurChamp> {
    let mut e: Vec<ErreurChamp> = Vec::new();
    if avec_code {
        if s.code.trim().is_empty() {
            e.push(("mo-code", "Le code est obligatoire.".into()));
        } else if trop_long(&s.code, LONGUEUR_CODE) {
            e.push((
                "mo-code",
                format!("Le code ne dépasse pas {LONGUEUR_CODE} caractères."),
            ));
        } else if !code_valide(&s.code) {
            e.push((
                "mo-code",
                "Le code ne contient que des lettres, des chiffres, « _ », « - » et « . ».".into(),
            ));
        }
    }
    if s.libelle.trim().is_empty() {
        e.push(("mo-libelle", "Le libellé est obligatoire.".into()));
    } else if trop_long(&s.libelle, LONGUEUR_LIBELLE) {
        e.push((
            "mo-libelle",
            format!("Le libellé ne dépasse pas {LONGUEUR_LIBELLE} caractères."),
        ));
    }
    if trop_long(&s.libelle_court, LONGUEUR_COURT) {
        e.push((
            "mo-court",
            format!("Le libellé court ne dépasse pas {LONGUEUR_COURT} caractères."),
        ));
    }
    if !couleur_valide(&s.couleur) {
        e.push((
            "mo-couleur",
            "La couleur s'écrit #RRGGBB (par exemple #2F6FED).".into(),
        ));
    }
    if trop_long(&s.famille, LONGUEUR_FAMILLE) {
        e.push((
            "mo-famille",
            format!("La famille ne dépasse pas {LONGUEUR_FAMILLE} caractères."),
        ));
    }
    let national = s.code_national.trim();
    if national.chars().count() > LONGUEUR_CODE_NATIONAL {
        e.push((
            "mo-national",
            format!("Le code national ne dépasse pas {LONGUEUR_CODE_NATIONAL} caractères."),
        ));
    } else if !national.chars().all(|c| c.is_ascii_alphanumeric()) {
        e.push((
            "mo-national",
            "Le code national ne contient que des lettres et des chiffres.".into(),
        ));
    }
    e
}

/// Corps de création, ou les erreurs de champ (rien n'est envoyé).
pub fn composer_creation(s: &SaisieFormMatiere) -> Result<MatiereSaisieDto, Vec<ErreurChamp>> {
    let erreurs = controler_champs(s, true);
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(MatiereSaisieDto {
        code: s.code.trim().to_string(),
        libelle: s.libelle.trim().to_string(),
        libelle_court: vide_en_none(&s.libelle_court),
        couleur: vide_en_none(&s.couleur),
        famille: vide_en_none(&s.famille),
        code_national: vide_en_none(&s.code_national),
    })
}

/// Modification : seuls les champs changés partent (« champ absent = inchangé » côté serveur), un champ
/// facultatif vidé part en chaîne vide (« effacer »). `Ok(None)` : rien n'a changé, rien n'est envoyé.
pub fn composer_modification(
    avant: &MatiereDto,
    s: &SaisieFormMatiere,
) -> Result<Option<MatiereModifDto>, Vec<ErreurChamp>> {
    let erreurs = controler_champs(s, false);
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    fn facultatif(avant: &Option<String>, saisi: &str) -> Option<String> {
        let nouveau = saisi.trim();
        let ancien = avant.as_deref().unwrap_or("");
        (nouveau != ancien).then(|| nouveau.to_string())
    }
    let m = MatiereModifDto {
        libelle: (s.libelle.trim() != avant.libelle).then(|| s.libelle.trim().to_string()),
        libelle_court: facultatif(&avant.libelle_court, &s.libelle_court),
        couleur: facultatif(&avant.couleur, &s.couleur),
        famille: facultatif(&avant.famille, &s.famille),
        code_national: facultatif(&avant.code_national, &s.code_national),
    };
    Ok((m != MatiereModifDto::default()).then_some(m))
}

pub fn est_archivee(m: &MatiereDto) -> bool {
    m.archivee_le.is_some()
}

/// Familles distinctes (triées) pour le filtre.
pub fn familles(matieres: &[MatiereDto]) -> Vec<String> {
    let mut f: Vec<String> = matieres
        .iter()
        .filter_map(|m| m.famille.clone())
        .filter(|f| !f.trim().is_empty())
        .collect();
    f.sort();
    f.dedup();
    f
}

fn minuscule_sans_accent(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            autre => autre,
        })
        .collect()
}

/// Filtre local (texte sur code, libellé, libellé court, code national ; famille exacte), trié par code.
pub fn filtrer_matieres(matieres: &[MatiereDto], texte: &str, famille: &str) -> Vec<MatiereDto> {
    let t = minuscule_sans_accent(texte.trim());
    let mut v: Vec<MatiereDto> = matieres
        .iter()
        .filter(|m| famille.is_empty() || m.famille.as_deref() == Some(famille))
        .filter(|m| {
            t.is_empty()
                || [
                    Some(m.code.as_str()),
                    Some(m.libelle.as_str()),
                    m.libelle_court.as_deref(),
                    m.code_national.as_deref(),
                ]
                .into_iter()
                .flatten()
                .any(|c| minuscule_sans_accent(c).contains(&t))
        })
        .cloned()
        .collect();
    v.sort_by_key(|a| a.code.to_uppercase());
    v
}

pub fn resume_matieres(affichees: usize, total: usize) -> String {
    match (affichees, total) {
        (0, _) => "Aucune matière.".to_string(),
        (a, t) if a == t => format!("{a} matière{}.", if a > 1 { "s" } else { "" }),
        (a, t) => format!(
            "{a} matière{} affichée{} sur {t}.",
            if a > 1 { "s" } else { "" },
            if a > 1 { "s" } else { "" }
        ),
    }
}

// ───── Offre ─────

pub fn offre_fermee(o: &OffreDto) -> bool {
    o.ferme_le.is_some()
}

pub fn etat_offre(o: &OffreDto) -> (&'static str, TonEtat) {
    if offre_fermee(o) {
        ("Fermée", TonEtat::Neutre)
    } else if o.ouvert_aux_voeux {
        ("Ouverte aux vœux", TonEtat::Ok)
    } else {
        ("En cours", TonEtat::Ok)
    }
}

/// Tri stable : ordre d'affichage, puis code.
pub fn trier_offres(mut offres: Vec<OffreDto>) -> Vec<OffreDto> {
    offres.sort_by(|a, b| {
        a.ordre
            .cmp(&b.ordre)
            .then_with(|| a.code.to_uppercase().cmp(&b.code.to_uppercase()))
    });
    offres
}

/// « 12 suivis, 3 en attente, capacité 15 » ; la capacité n'est dite que si elle est fixée.
pub fn resume_effectifs(o: &OffreDto) -> String {
    let mut p = vec![format!(
        "{} suivi{}",
        o.nb_suivis,
        if o.nb_suivis > 1 { "s" } else { "" }
    )];
    if o.nb_en_attente > 0 {
        p.push(format!("{} en attente de décision", o.nb_en_attente));
    }
    if let Some(c) = o.capacite {
        p.push(format!("capacité {c}"));
    }
    p.join(", ")
}

/// Vrai si l'offre est pleine : n'est dit que si la capacité est fixée (le serveur reste juge des inscriptions).
pub fn offre_pleine(o: &OffreDto) -> bool {
    o.capacite
        .is_some_and(|c| c > 0 && o.nb_suivis >= i64::from(c))
}

pub fn filtrer_offres(offres: &[OffreDto], texte: &str, afficher_fermees: bool) -> Vec<OffreDto> {
    let t = minuscule_sans_accent(texte.trim());
    offres
        .iter()
        .filter(|o| afficher_fermees || !offre_fermee(o))
        .filter(|o| {
            t.is_empty()
                || minuscule_sans_accent(&o.code).contains(&t)
                || minuscule_sans_accent(&o.libelle).contains(&t)
        })
        .cloned()
        .collect()
}

/// Corps de la fermeture (aperçu d'abord : `confirmer = false`). Motif obligatoire, date d'effet facultative.
pub fn composer_fermeture(
    motif: &str,
    effet: &str,
    confirmer: bool,
) -> Result<FermetureOffreDto, Vec<ErreurChamp>> {
    let mut e: Vec<ErreurChamp> = Vec::new();
    let m = motif.trim();
    if m.is_empty() {
        e.push(("of-motif", "Le motif est obligatoire.".into()));
    } else if m.chars().count() > LONGUEUR_MOTIF {
        e.push((
            "of-motif",
            format!("Le motif ne dépasse pas {LONGUEUR_MOTIF} caractères."),
        ));
    }
    let date = match effet.trim() {
        "" => None,
        d => match NaiveDate::parse_from_str(d, "%Y-%m-%d") {
            Ok(d) => Some(d),
            Err(_) => {
                e.push(("of-effet", "La date d'effet n'est pas valide.".into()));
                None
            }
        },
    };
    if !e.is_empty() {
        return Err(e);
    }
    Ok(FermetureOffreDto {
        motif: m.to_string(),
        effet: date,
        confirmer,
    })
}

/// Phrase de l'aperçu : ce que la fermeture touche, en nombres seulement (aucun nom d'élève).
pub fn phrase_apercu(a: &ApercuFermetureDto) -> String {
    let acceptes = match a.nb_acceptes {
        0 => "Aucun élève ne suit actuellement cet enseignement".to_string(),
        1 => "1 élève suit cet enseignement".to_string(),
        n => format!("{n} élèves suivent cet enseignement"),
    };
    let attente = match a.nb_en_attente {
        0 => String::new(),
        1 => ", 1 choix attend une décision".to_string(),
        n => format!(", {n} choix attendent une décision"),
    };
    format!("{acceptes}{attente}.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn matiere(code: &str, libelle: &str) -> MatiereDto {
        MatiereDto {
            id: Uuid::nil(),
            code: code.into(),
            libelle: libelle.into(),
            libelle_court: None,
            couleur: None,
            famille: None,
            parent_id: None,
            code_national: None,
            source_nomenclature: None,
            archivee_le: None,
        }
    }

    fn offre(code: &str, ordre: i16) -> OffreDto {
        OffreDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            code: code.into(),
            libelle: format!("Offre {code}"),
            matiere_id: None,
            modalite: "commun".into(),
            code_modalite_election: None,
            admission: "libre".into(),
            hors_contrat: false,
            capacite: None,
            ouvert_aux_voeux: false,
            public_type: "classe".into(),
            date_limite_choix: None,
            ordre,
            source: "manuelle".into(),
            ferme_le: None,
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
    fn la_creation_exige_code_et_libelle() {
        let e = composer_creation(&SaisieFormMatiere::default()).unwrap_err();
        let champs: Vec<_> = e.iter().map(|(c, _)| *c).collect();
        assert!(champs.contains(&"mo-code") && champs.contains(&"mo-libelle"));
    }

    #[test]
    fn un_code_avec_espace_ou_symbole_est_refuse() {
        for c in ["MATHS 1", "MA/TH", "é!"] {
            let s = SaisieFormMatiere {
                code: c.into(),
                libelle: "Maths".into(),
                ..Default::default()
            };
            assert!(composer_creation(&s).is_err(), "{c}");
        }
        let s = SaisieFormMatiere {
            code: " MATH-1.a_b ".into(),
            libelle: "Maths".into(),
            ..Default::default()
        };
        assert_eq!(composer_creation(&s).unwrap().code, "MATH-1.a_b");
    }

    #[test]
    fn la_couleur_doit_etre_hexadecimale() {
        assert!(couleur_valide("") && couleur_valide("#2F6FED") && couleur_valide("#abcdef"));
        for c in ["2F6FED", "#2F6FE", "#2F6FEG", "rouge", "#2F6FED0"] {
            assert!(!couleur_valide(c), "{c}");
        }
    }

    #[test]
    fn le_code_national_est_alphanumerique() {
        let s = SaisieFormMatiere {
            code: "M".into(),
            libelle: "M".into(),
            code_national: "AB-1".into(),
            ..Default::default()
        };
        assert!(composer_creation(&s)
            .unwrap_err()
            .iter()
            .any(|(c, _)| *c == "mo-national"));
    }

    #[test]
    fn les_champs_vides_partent_en_absent_a_la_creation() {
        let s = SaisieFormMatiere {
            code: "FR".into(),
            libelle: " Français ".into(),
            famille: "  ".into(),
            ..Default::default()
        };
        let c = composer_creation(&s).unwrap();
        assert_eq!(c.libelle, "Français");
        assert!(c.famille.is_none() && c.couleur.is_none() && c.libelle_court.is_none());
    }

    #[test]
    fn rien_ne_part_si_rien_ne_change() {
        let mut m = matiere("FR", "Français");
        m.famille = Some("Lettres".into());
        let s = SaisieFormMatiere::depuis(&m);
        assert_eq!(composer_modification(&m, &s).unwrap(), None);
    }

    #[test]
    fn seuls_les_champs_changes_partent_et_vider_efface() {
        let mut m = matiere("FR", "Français");
        m.famille = Some("Lettres".into());
        let mut s = SaisieFormMatiere::depuis(&m);
        s.libelle = "Lettres modernes".into();
        s.famille = String::new();
        let modif = composer_modification(&m, &s).unwrap().unwrap();
        assert_eq!(modif.libelle.as_deref(), Some("Lettres modernes"));
        assert_eq!(modif.famille.as_deref(), Some(""), "vide = effacer");
        assert!(modif.couleur.is_none() && modif.code_national.is_none());
        let json = serde_json::to_value(&modif).unwrap();
        assert!(json.get("couleur").is_none(), "champ absent = inchangé");
    }

    #[test]
    fn le_filtre_ignore_accents_et_casse_et_trie_par_code() {
        let mut a = matiere("HG", "Histoire-géographie");
        a.famille = Some("Humanités".into());
        let b = matiere("EPS", "Éducation physique");
        let c = matiere("anglais", "Anglais LV1");
        let tout = vec![a, b, c];
        let r = filtrer_matieres(&tout, "education", "");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].code, "EPS");
        let r = filtrer_matieres(&tout, "", "");
        assert_eq!(
            r.iter().map(|m| m.code.as_str()).collect::<Vec<_>>(),
            ["anglais", "EPS", "HG"]
        );
        assert_eq!(filtrer_matieres(&tout, "", "Humanités").len(), 1);
        assert_eq!(familles(&tout), vec!["Humanités".to_string()]);
    }

    #[test]
    fn les_listes_fermees_connaissent_toutes_les_valeurs_du_serveur() {
        assert_eq!(libelle_modalite("specialite"), "Spécialité");
        assert_eq!(libelle_admission("sur_dossier"), "Sur dossier");
        assert_eq!(libelle_public("groupe"), "Groupe");
        assert_eq!(libelle_modalite("x"), "Modalité inconnue");
        assert_eq!(MODALITES.len(), 10);
    }

    #[test]
    fn les_offres_sont_triees_par_ordre_puis_code() {
        let v = trier_offres(vec![offre("b", 2), offre("a", 2), offre("z", 1)]);
        assert_eq!(
            v.iter().map(|o| o.code.as_str()).collect::<Vec<_>>(),
            ["z", "a", "b"]
        );
    }

    #[test]
    fn les_effectifs_disent_la_capacite_seulement_si_fixee() {
        let mut o = offre("LV2", 1);
        o.nb_suivis = 1;
        assert_eq!(resume_effectifs(&o), "1 suivi");
        o.nb_suivis = 15;
        o.nb_en_attente = 2;
        o.capacite = Some(15);
        assert_eq!(
            resume_effectifs(&o),
            "15 suivis, 2 en attente de décision, capacité 15"
        );
        assert!(offre_pleine(&o));
        o.capacite = None;
        assert!(!offre_pleine(&o));
    }

    #[test]
    fn les_offres_fermees_sont_masquees_par_defaut() {
        let mut f = offre("A", 1);
        f.ferme_le = Some(chrono::Utc::now());
        let tout = vec![f, offre("B", 2)];
        assert_eq!(filtrer_offres(&tout, "", false).len(), 1);
        assert_eq!(filtrer_offres(&tout, "", true).len(), 2);
        assert_eq!(etat_offre(&tout[0]).0, "Fermée");
    }

    #[test]
    fn la_fermeture_exige_un_motif_et_une_date_valide() {
        assert!(composer_fermeture(" ", "", false).is_err());
        assert!(composer_fermeture("Plus d'enseignant", "31/12/2026", false).is_err());
        let f = composer_fermeture("Plus d'enseignant", "2027-01-04", false).unwrap();
        assert!(!f.confirmer);
        assert_eq!(f.effet, NaiveDate::from_ymd_opt(2027, 1, 4));
        assert!(composer_fermeture("x", "", true).unwrap().confirmer);
    }

    #[test]
    fn l_apercu_ne_dit_que_des_nombres() {
        let a = ApercuFermetureDto {
            offre_id: Uuid::nil(),
            ferme: false,
            nb_acceptes: 12,
            nb_en_attente: 1,
        };
        assert_eq!(
            phrase_apercu(&a),
            "12 élèves suivent cet enseignement, 1 choix attend une décision."
        );
        let a = ApercuFermetureDto {
            nb_acceptes: 0,
            nb_en_attente: 0,
            ..a
        };
        assert_eq!(
            phrase_apercu(&a),
            "Aucun élève ne suit actuellement cet enseignement."
        );
    }

    #[test]
    fn la_section_inconnue_retombe_sur_les_matieres() {
        assert_eq!(Section::depuis_code("offre"), Section::Offre);
        assert_eq!(Section::depuis_code("?"), Section::Matieres);
        assert_eq!(Section::depuis_code(Section::Offre.code()), Section::Offre);
    }
}
