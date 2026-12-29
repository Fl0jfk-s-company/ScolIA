//! Logique d'écran pure des référentiels de compétences et des paramètres de l'année (socle 22, lot C1), sans Leptos
//! ni réseau, testée en natif.
//!
//! Aucune règle métier ici : qui peut créer, publier ou régler, ce qui est figé, la version en vigueur et le retrait
//! d'une version précédente restent décidés par le serveur. L'écran met en forme, contrôle la saisie avant l'envoi
//! avec les mêmes bornes (listes fermées d'`ent-types`, gardées par un test de parité côté serveur) et dit à l'avance ce
//! que la publication refuserait (version vide, item sans composante), sans jamais s'y substituer.

use std::collections::{HashMap, HashSet};

use ent_types::competences::{
    ElementDto, NouveauReferentielDto, NouvelElementDto, ReferentielDto, ReglageParametreDto,
    VersionDetailDto, VersionDto, CODE_MAX, ECHELLES, ECHELLES_ELEMENT, LIBELLE_ELEMENT_MAX,
    LIBELLE_REFERENTIEL_MAX, METHODES, MODES, NATURES, OUVERTURE_MAX, SEUIL_MAX, SEUIL_MIN,
};
use uuid::Uuid;

/// Valeurs d'un niveau pas encore réglé (celles de la base : l'écran ne les invente pas, il les annonce).
pub const MODE_DEFAUT: &str = "notes";
pub const ECHELLE_DEFAUT: &str = "maitrise";
pub const METHODE_DEFAUT: &str = "plus_recent";
pub const SEUIL_DEFAUT: i16 = 2;
pub const OUVERTURE_DEFAUT: i16 = 30;

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "Brouillon",
        "publiee" => "En vigueur",
        "retiree" => "Retirée",
        _ => "État inconnu",
    }
}

pub fn libelle_origine(origine: &str) -> &'static str {
    match origine {
        "national" => "National",
        "etablissement" => "Établissement",
        _ => "Autre",
    }
}

pub fn libelle_nature(nature: &str) -> &'static str {
    match nature {
        "bloc" => "Bloc",
        "competence" => "Compétence",
        "item" => "Item",
        _ => "Élément",
    }
}

pub fn libelle_mode(mode: &str) -> &'static str {
    match mode {
        "notes" => "Notes seules",
        "positionnements" => "Positionnements seuls",
        "les_deux" => "Notes et positionnements",
        _ => "Mode inconnu",
    }
}

pub fn libelle_echelle(echelle: &str) -> &'static str {
    match echelle {
        "maitrise" => "Maîtrise (4 niveaux)",
        "atteinte" => "Atteinte des attendus",
        _ => "Échelle inconnue",
    }
}

/// Échelle propre d'un élément (lot C7a) : `None` = l'élément suit l'échelle de l'année du niveau de l'élève.
pub fn libelle_echelle_element(echelle: Option<&str>) -> &'static str {
    match echelle {
        None => "Échelle de l'année",
        Some("cecrl") => "CECRL (langues vivantes)",
        Some("lsl") => "Livret scolaire du lycée (4 degrés)",
        Some("acquis") => "Acquis du référentiel de diplôme",
        Some(_) => "Échelle inconnue",
    }
}

pub fn options_echelles_element() -> Vec<(String, String)> {
    let mut v = vec![(String::new(), libelle_echelle_element(None).to_string())];
    v.extend(ECHELLES_ELEMENT.iter().map(|e| {
        (
            (*e).to_string(),
            libelle_echelle_element(Some(e)).to_string(),
        )
    }));
    v
}

/// Un bloc de regroupement ou un élément retiré n'a pas d'échelle propre (le serveur le refuse).
pub fn echelle_reglable(e: &ElementDto) -> bool {
    e.nature != "bloc" && e.retire_le.is_none()
}

pub fn libelle_methode(methode: &str) -> &'static str {
    match methode {
        "plus_recent" => "Le positionnement le plus récent",
        "meilleur" => "Le meilleur positionnement",
        _ => "Méthode inconnue",
    }
}

/// Options (valeur, libellé) d'une liste fermée, dans l'ordre d'`ent-types`.
pub fn options(valeurs: &[&str], libelle: fn(&str) -> &'static str) -> Vec<(String, String)> {
    valeurs
        .iter()
        .map(|v| ((*v).to_string(), libelle(v).to_string()))
        .collect()
}

pub fn options_modes() -> Vec<(String, String)> {
    options(&MODES, libelle_mode)
}
pub fn options_echelles() -> Vec<(String, String)> {
    options(&ECHELLES, libelle_echelle)
}
pub fn options_methodes() -> Vec<(String, String)> {
    options(&METHODES, libelle_methode)
}
pub fn options_natures() -> Vec<(String, String)> {
    options(&NATURES, libelle_nature)
}

/// Même règle que le serveur : ASCII alphanumérique, point, tiret, tiret bas, 40 caractères au plus.
pub fn code_valide(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= CODE_MAX
        && c.chars()
            .all(|x| x.is_ascii_alphanumeric() || matches!(x, '.' | '_' | '-'))
}

/// Texte d'une ligne : ni vide, ni plus long que la borne, ni saut de ligne.
fn ligne_valide(t: &str, max: usize) -> bool {
    let n = t.chars().count();
    n >= 1 && n <= max && !t.chars().any(char::is_control)
}

// ───────────────────────────── Référentiels ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErreursReferentiel {
    pub code: Option<String>,
    pub libelle: Option<String>,
}

/// Contrôle la création d'un référentiel d'établissement (le serveur revérifie).
pub fn verifier_referentiel(
    code: &str,
    libelle: &str,
) -> Result<NouveauReferentielDto, ErreursReferentiel> {
    let (code, libelle) = (code.trim(), libelle.trim());
    let mut e = ErreursReferentiel::default();
    if !code_valide(code) {
        e.code = Some(format!(
            "Un code de 1 à {CODE_MAX} caractères : lettres sans accent, chiffres, point, tiret ou tiret bas."
        ));
    }
    if !ligne_valide(libelle, LIBELLE_REFERENTIEL_MAX) {
        e.libelle = Some(format!(
            "Un libellé de 1 à {LIBELLE_REFERENTIEL_MAX} caractères, sur une ligne."
        ));
    }
    if e == ErreursReferentiel::default() {
        Ok(NouveauReferentielDto {
            code: code.to_string(),
            libelle: libelle.to_string(),
            matiere_id: None,
            diplome_code: None,
        })
    } else {
        Err(e)
    }
}

/// Version en vigueur (publiée) d'un référentiel, s'il y en a une.
pub fn version_en_vigueur(r: &ReferentielDto) -> Option<&VersionDto> {
    r.versions.iter().find(|v| v.etat == "publiee")
}

/// Brouillon ouvert, s'il y en a un (le serveur n'en admet qu'un).
pub fn brouillon(r: &ReferentielDto) -> Option<&VersionDto> {
    r.versions.iter().find(|v| v.etat == "brouillon")
}

/// Un nouveau brouillon se copie de la version en vigueur : proposé seulement s'il y en a une et qu'aucun brouillon n'est ouvert.
pub fn peut_ouvrir_brouillon(r: &ReferentielDto) -> bool {
    version_en_vigueur(r).is_some() && brouillon(r).is_none()
}

/// Versions de la plus récente à la plus ancienne.
pub fn versions_recentes(r: &ReferentielDto) -> Vec<&VersionDto> {
    let mut v: Vec<&VersionDto> = r.versions.iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.numero));
    v
}

/// Résumé de la ligne d'un référentiel dans la liste.
pub fn resume_versions(r: &ReferentielDto) -> String {
    match (version_en_vigueur(r), brouillon(r)) {
        (Some(v), Some(_)) => format!("Version {} en vigueur, un brouillon ouvert", v.numero),
        (Some(v), None) => format!("Version {} en vigueur", v.numero),
        (None, Some(b)) => format!("Brouillon {} à publier", b.numero),
        (None, None) => "Aucune version en vigueur".to_string(),
    }
}

// ───────────────────────────── Éléments ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErreursElement {
    pub nature: Option<String>,
    pub code: Option<String>,
    pub libelle: Option<String>,
    pub famille: Option<String>,
    pub composante: Option<String>,
    pub parent: Option<String>,
}

impl ErreursElement {
    fn vide(&self) -> bool {
        *self == Self::default()
    }
}

/// Contrôle l'ajout d'un élément dans un brouillon. `parent` : valeur du sélecteur (« » = à la racine).
/// Un item doit porter une composante du socle : le serveur ne l'exige qu'à la publication, l'écran le demande dès
/// l'ajout pour qu'aucune version ne soit bloquée au dernier moment.
pub fn verifier_element(
    nature: &str,
    code: &str,
    libelle: &str,
    famille: &str,
    composante: &str,
    parent: &str,
    existants: &[ElementDto],
) -> Result<NouvelElementDto, Box<ErreursElement>> {
    let (code, libelle, famille) = (code.trim(), libelle.trim(), famille.trim());
    let mut e = ErreursElement::default();
    if !NATURES.contains(&nature) {
        e.nature = Some("Choisissez bloc, compétence ou item.".into());
    }
    if !code_valide(code) {
        e.code = Some(format!(
            "Un code de 1 à {CODE_MAX} caractères : lettres sans accent, chiffres, point, tiret ou tiret bas."
        ));
    } else if existants.iter().any(|x| x.code == code) {
        e.code = Some("Un élément porte déjà ce code dans cette version.".into());
    }
    if !ligne_valide(libelle, LIBELLE_ELEMENT_MAX) {
        e.libelle = Some(format!(
            "Un libellé de 1 à {LIBELLE_ELEMENT_MAX} caractères, sur une ligne."
        ));
    }
    if !famille.is_empty() && !ligne_valide(famille, LIBELLE_ELEMENT_MAX) {
        e.famille = Some(format!(
            "Au plus {LIBELLE_ELEMENT_MAX} caractères, sur une ligne."
        ));
    }
    if nature == "item" && composante.is_empty() {
        e.composante = Some("Un item se rattache à une composante du socle.".into());
    }
    let parent_id = if parent.is_empty() {
        None
    } else {
        match Uuid::parse_str(parent) {
            Ok(p) if existants.iter().any(|x| x.id == p) => Some(p),
            _ => {
                e.parent = Some("Ce parent n'existe plus dans cette version.".into());
                None
            }
        }
    };
    if e.vide() {
        Ok(NouvelElementDto {
            parent_id,
            nature: nature.to_string(),
            code: code.to_string(),
            libelle_officiel: libelle.to_string(),
            libelle_famille: (!famille.is_empty()).then(|| famille.to_string()),
            composante: (!composante.is_empty()).then(|| composante.to_string()),
            ordre: None,
            niveaux: vec![],
        })
    } else {
        Err(Box::new(e))
    }
}

/// Une ligne collée depuis un tableur : « nature ; code ; libellé ; code du parent ; composante » (les deux derniers
/// facultatifs, sauf la composante d'un item). Le séparateur peut être « ; » ou une tabulation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneImport {
    pub numero: usize,
    pub nature: String,
    pub code: String,
    pub libelle: String,
    pub parent_code: String,
    pub composante: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneArbre {
    pub element: ElementDto,
    pub profondeur: usize,
}

/// Lignes à importer. Une seule ligne fautive refuse tout le collage, avec son numéro : rien n'est ajouté à moitié par
/// erreur de saisie. Les codes en double (dans le collage ou dans la version) sont refusés ; un parent doit exister déjà
/// dans la version ou être écrit plus haut.
pub fn lignes_import(texte: &str, existants: &[ElementDto]) -> Result<Vec<LigneImport>, String> {
    let mut codes: HashSet<String> = existants.iter().map(|x| x.code.clone()).collect();
    let mut l = Vec::new();
    for (i, brut) in texte.lines().enumerate() {
        let numero = i + 1;
        if brut.trim().is_empty() {
            continue;
        }
        let sep = if brut.contains('\t') { '\t' } else { ';' };
        let c: Vec<&str> = brut.split(sep).map(str::trim).collect();
        let champ = |n: usize| c.get(n).copied().unwrap_or_default().to_string();
        let (nature, code, libelle, parent_code, composante) = (
            champ(0).to_lowercase().replace('é', "e"),
            champ(1),
            champ(2),
            champ(3),
            champ(4),
        );
        if let Err(e) = verifier_element(&nature, &code, &libelle, "", &composante, "", existants) {
            let motif = [e.nature, e.code, e.libelle, e.composante]
                .into_iter()
                .flatten()
                .next()
                .unwrap_or_default();
            return Err(format!("Ligne {numero} : {motif}"));
        }
        if !parent_code.is_empty() && !codes.contains(&parent_code) {
            return Err(format!(
                "Ligne {numero} : le parent « {parent_code} » doit être écrit plus haut."
            ));
        }
        if !codes.insert(code.clone()) {
            return Err(format!(
                "Ligne {numero} : le code « {code} » est déjà pris."
            ));
        }
        l.push(LigneImport {
            numero,
            nature,
            code,
            libelle,
            parent_code,
            composante,
        });
    }
    if l.is_empty() {
        return Err("Collez au moins une ligne.".into());
    }
    Ok(l)
}

/// Éléments en arbre, parents avant enfants, frères par `ordre` puis `code`. Un élément dont le parent est absent
/// (ou en boucle) est rangé à la racine plutôt que perdu : aucun élément ne disparaît de l'écran.
pub fn arbre(elements: &[ElementDto]) -> Vec<LigneArbre> {
    let ids: HashSet<Uuid> = elements.iter().map(|e| e.id).collect();
    let mut enfants: HashMap<Option<Uuid>, Vec<&ElementDto>> = HashMap::new();
    for e in elements {
        let parent = e.parent_id.filter(|p| ids.contains(p) && *p != e.id);
        enfants.entry(parent).or_default().push(e);
    }
    for v in enfants.values_mut() {
        v.sort_by(|a, b| (a.ordre, &a.code).cmp(&(b.ordre, &b.code)));
    }
    let mut sortie = Vec::with_capacity(elements.len());
    let mut vus: HashSet<Uuid> = HashSet::new();
    fn descendre(
        parent: Option<Uuid>,
        profondeur: usize,
        enfants: &HashMap<Option<Uuid>, Vec<&ElementDto>>,
        vus: &mut HashSet<Uuid>,
        sortie: &mut Vec<LigneArbre>,
    ) {
        for e in enfants.get(&parent).into_iter().flatten() {
            if !vus.insert(e.id) {
                continue;
            }
            sortie.push(LigneArbre {
                element: (*e).clone(),
                profondeur,
            });
            descendre(Some(e.id), profondeur + 1, enfants, vus, sortie);
        }
    }
    descendre(None, 0, &enfants, &mut vus, &mut sortie);
    // Boucle de parents : ce qui n'a pas été atteint est ajouté à la racine.
    for e in elements {
        if !vus.contains(&e.id) {
            vus.insert(e.id);
            sortie.push(LigneArbre {
                element: e.clone(),
                profondeur: 0,
            });
        }
    }
    sortie
}

/// Parents possibles pour un nouvel élément : tout ce qui n'est pas un item et n'est pas retiré.
pub fn parents_possibles(elements: &[ElementDto]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "À la racine".to_string())];
    v.extend(
        arbre(elements)
            .into_iter()
            .filter(|l| l.element.nature != "item" && l.element.retire_le.is_none())
            .map(|l| {
                (
                    l.element.id.to_string(),
                    format!("{} — {}", l.element.code, l.element.libelle_officiel),
                )
            }),
    );
    v
}

/// Items actifs sans composante : ce que la publication refuserait.
pub fn items_sans_composante(elements: &[ElementDto]) -> Vec<&ElementDto> {
    elements
        .iter()
        .filter(|e| e.nature == "item" && e.retire_le.is_none() && e.composante.is_none())
        .collect()
}

/// Pourquoi la publication serait refusée, d'après ce que l'écran voit (liste vide = rien à signaler ; le serveur reste juge).
pub fn obstacles_publication(d: &VersionDetailDto) -> Vec<String> {
    let mut v = Vec::new();
    if d.version.etat != "brouillon" {
        return v;
    }
    let actifs = d.elements.iter().filter(|e| e.retire_le.is_none()).count();
    if actifs == 0 {
        v.push("La version est vide : ajoutez au moins un élément.".to_string());
    }
    let sans = items_sans_composante(&d.elements);
    if !sans.is_empty() {
        let codes: Vec<&str> = sans.iter().take(5).map(|e| e.code.as_str()).collect();
        let suite = if sans.len() > 5 { ", …" } else { "" };
        v.push(format!(
            "{} item(s) sans composante du socle : {}{suite}.",
            sans.len(),
            codes.join(", ")
        ));
    }
    v
}

/// Un élément se supprime tant que la version est un brouillon ; ensuite il se retire (jamais supprimé, R-C17).
pub fn geste_element(d: &VersionDetailDto, e: &ElementDto) -> GesteElement {
    if e.retire_le.is_some() {
        GesteElement::Aucun
    } else if d.version.etat == "brouillon" {
        // Un élément qui a des enfants ne se supprime pas (le serveur refuse) : on supprime d'abord les enfants.
        if d.elements.iter().any(|x| x.parent_id == Some(e.id)) {
            GesteElement::Aucun
        } else {
            GesteElement::Supprimer
        }
    } else if d.version.etat == "publiee" {
        GesteElement::Retirer
    } else {
        GesteElement::Aucun
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GesteElement {
    Supprimer,
    Retirer,
    Aucun,
}

/// Un élément s'adapte s'il est ordinaire, positionnable et non retiré (le serveur reste juge).
pub fn adaptable(e: &ElementDto) -> bool {
    !e.adapte && e.retire_le.is_none() && e.nature != "bloc"
}

/// Saisie d'un élément adapté : erreurs (code, libellé) ou corps à envoyer.
pub fn verifier_adaptation(
    code: &str,
    libelle: &str,
    famille: &str,
) -> Result<ent_types::competences::AdapterElementDto, (Option<String>, Option<String>)> {
    let (code, libelle, famille) = (code.trim(), libelle.trim(), famille.trim());
    let e_code = code.is_empty().then(|| "Indiquez un code.".to_string());
    let e_libelle = libelle
        .is_empty()
        .then(|| "Indiquez le libellé adapté.".to_string());
    if e_code.is_some() || e_libelle.is_some() {
        return Err((e_code, e_libelle));
    }
    Ok(ent_types::competences::AdapterElementDto {
        code: code.to_string(),
        libelle_officiel: libelle.to_string(),
        libelle_famille: (!famille.is_empty()).then(|| famille.to_string()),
    })
}

/// Phrase lue par le lecteur d'écran pour une ligne d'élément (ne dépend pas de la couleur ni de l'indentation).
pub fn phrase_element(l: &LigneArbre) -> String {
    let e = &l.element;
    let mut s = format!(
        "{} {}, niveau {} : {}",
        libelle_nature(&e.nature),
        e.code,
        l.profondeur + 1,
        e.libelle_officiel
    );
    if e.retire_le.is_some() {
        s.push_str(", retiré");
    }
    s
}

// ───────────────────────────── Paramètres ─────────────────────────────

/// En 3ᵉ les notes restent obligatoires : le mode « positionnements seuls » n'existe pas (le serveur reconnaît le niveau
/// à son code, qui commence par « 3 »). L'écran ne propose pas ce mode ; le serveur refuserait de toute façon.
pub fn niveau_de_troisieme(code_niveau: &str) -> bool {
    code_niveau.trim_start().starts_with('3')
}

pub fn modes_proposes(code_niveau: &str) -> Vec<(String, String)> {
    options_modes()
        .into_iter()
        .filter(|(v, _)| !(niveau_de_troisieme(code_niveau) && v == "positionnements"))
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErreursReglage {
    pub mode: Option<String>,
    pub echelle: Option<String>,
    pub methode: Option<String>,
    pub seuil: Option<String>,
    pub ouverture: Option<String>,
}

/// Saisie brute du formulaire de réglage (texte tel que tapé ou choisi).
#[derive(Clone, Debug)]
pub struct SaisieReglage<'a> {
    pub mode: &'a str,
    pub echelle: &'a str,
    pub methode: &'a str,
    pub seuil: &'a str,
    pub ouverture: &'a str,
}

/// Contrôle le réglage d'un niveau avant l'envoi (le serveur revérifie, et refuse un niveau figé).
pub fn verifier_reglage(
    annee: Uuid,
    niveau: Uuid,
    code_niveau: &str,
    saisie: &SaisieReglage<'_>,
) -> Result<ReglageParametreDto, Box<ErreursReglage>> {
    let SaisieReglage {
        mode,
        echelle,
        methode,
        seuil,
        ouverture,
    } = *saisie;
    let mut e = ErreursReglage::default();
    if !MODES.contains(&mode) {
        e.mode = Some("Choisissez un mode.".into());
    } else if niveau_de_troisieme(code_niveau) && mode == "positionnements" {
        e.mode = Some("En 3e, les notes sont obligatoires : ce mode n'existe pas.".into());
    }
    if !ECHELLES.contains(&echelle) {
        e.echelle = Some("Choisissez une échelle.".into());
    }
    if !METHODES.contains(&methode) {
        e.methode = Some("Choisissez une méthode.".into());
    }
    let seuil_n = seuil
        .trim()
        .parse::<i16>()
        .ok()
        .filter(|n| (SEUIL_MIN..=SEUIL_MAX).contains(n));
    if seuil_n.is_none() {
        e.seuil = Some(format!("Un nombre entier de {SEUIL_MIN} à {SEUIL_MAX}."));
    }
    let ouverture_n = ouverture
        .trim()
        .parse::<i16>()
        .ok()
        .filter(|n| (0..=OUVERTURE_MAX).contains(n));
    if ouverture_n.is_none() {
        e.ouverture = Some(format!("Un nombre de jours entier de 0 à {OUVERTURE_MAX}."));
    }
    if e == ErreursReglage::default() {
        Ok(ReglageParametreDto {
            annee_id: annee,
            niveau_id: niveau,
            mode: mode.to_string(),
            echelle_code: echelle.to_string(),
            methode_synthese: methode.to_string(),
            seuil_elements: seuil_n,
            ouverture_bilan_jours: ouverture_n,
        })
    } else {
        Err(Box::new(e))
    }
}

/// Phrase d'un niveau réglé pour le tableau (lue telle quelle par le lecteur d'écran).
pub fn phrase_parametre(p: &ent_types::competences::ParametreDto) -> String {
    format!(
        "{} ; {} ; synthèse : {} ; au moins {} élément(s) ; bilan ouvert {} jour(s) avant la fin{}",
        libelle_mode(&p.mode),
        libelle_echelle(&p.echelle_code),
        libelle_methode(&p.methode_synthese).to_lowercase(),
        p.seuil_elements,
        p.ouverture_bilan_jours,
        if p.fige { " ; figé" } else { "" }
    )
}

/// Erreur après laquelle l'écriture a pu aboutir quand même (délai, coupure, 5xx) : l'écran recharge avant de proposer
/// de réessayer, sinon on créerait un doublon.
pub fn resultat_incertain(e: &ent_web_api::ApiError) -> bool {
    matches!(
        e,
        ent_web_api::ApiError::Reseau(_)
            | ent_web_api::ApiError::Serveur(..)
            | ent_web_api::ApiError::Decodage(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::competences::ParametreDto;

    fn id() -> Uuid {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(1);
        Uuid::from_u128(u128::from(N.fetch_add(1, Ordering::Relaxed)))
    }

    fn el(
        code: &str,
        nature: &str,
        parent: Option<Uuid>,
        ordre: i32,
        composante: Option<&str>,
    ) -> ElementDto {
        ElementDto {
            id: id(),
            parent_id: parent,
            nature: nature.into(),
            code: code.into(),
            libelle_officiel: format!("Libellé {code}"),
            libelle_famille: None,
            composante: composante.map(str::to_string),
            adapte: false,
            ordre,
            retire_le: None,
            niveaux: vec![],
        }
    }

    fn version(etat: &str, numero: i32) -> VersionDto {
        VersionDto {
            id: id(),
            numero,
            etat: etat.into(),
            valable_du: None,
            valable_au: None,
            publie_le: None,
            nb_elements: 0,
        }
    }

    fn referentiel(versions: Vec<VersionDto>) -> ReferentielDto {
        ReferentielDto {
            id: id(),
            origine: "etablissement".into(),
            code: "FR".into(),
            libelle: "Français".into(),
            matiere_id: None,
            diplome_code: None,
            versions,
        }
    }

    #[test]
    fn un_element_adapte_ou_retire_ne_s_adapte_pas_et_la_saisie_est_verifiee() {
        assert!(super::verifier_adaptation("C1-A", " Lire une phrase ", "")
            .is_ok_and(|c| c.libelle_officiel == "Lire une phrase" && c.libelle_famille.is_none()));
        assert_eq!(
            super::verifier_adaptation(" ", "", "x")
                .map(|_| ())
                .map_err(|(a, b)| a.is_some() && b.is_some()),
            Err(true)
        );
    }

    #[test]
    fn un_code_est_ascii_et_borne_comme_le_serveur() {
        assert!(code_valide("fra.1-a_b"));
        assert!(!code_valide(""));
        assert!(!code_valide("é"));
        assert!(!code_valide("a b"));
        assert!(!code_valide(&"a".repeat(CODE_MAX + 1)));
        assert!(code_valide(&"a".repeat(CODE_MAX)));
    }

    #[test]
    fn la_creation_d_un_referentiel_dit_ce_qui_manque() {
        let e = verifier_referentiel(" ", "").unwrap_err();
        assert!(e.code.is_some() && e.libelle.is_some());
        let ok = verifier_referentiel(" FR ", " Français ").unwrap();
        assert_eq!((ok.code.as_str(), ok.libelle.as_str()), ("FR", "Français"));
        assert!(verifier_referentiel("FR", "deux\nlignes")
            .unwrap_err()
            .libelle
            .is_some());
        assert!(
            verifier_referentiel("FR", &"x".repeat(LIBELLE_REFERENTIEL_MAX + 1))
                .unwrap_err()
                .libelle
                .is_some()
        );
    }

    #[test]
    fn brouillon_et_version_en_vigueur() {
        let r = referentiel(vec![version("retiree", 1), version("publiee", 2)]);
        assert_eq!(version_en_vigueur(&r).unwrap().numero, 2);
        assert!(
            peut_ouvrir_brouillon(&r),
            "version en vigueur et pas de brouillon"
        );
        assert_eq!(resume_versions(&r), "Version 2 en vigueur");
        let r = referentiel(vec![version("publiee", 2), version("brouillon", 3)]);
        assert!(!peut_ouvrir_brouillon(&r), "un seul brouillon à la fois");
        assert_eq!(
            resume_versions(&r),
            "Version 2 en vigueur, un brouillon ouvert"
        );
        let r = referentiel(vec![version("brouillon", 1)]);
        assert!(
            !peut_ouvrir_brouillon(&r),
            "rien à copier tant que rien n'est publié"
        );
        assert_eq!(resume_versions(&r), "Brouillon 1 à publier");
        assert_eq!(
            resume_versions(&referentiel(vec![])),
            "Aucune version en vigueur"
        );
        let r = referentiel(vec![
            version("retiree", 1),
            version("publiee", 3),
            version("brouillon", 4),
        ]);
        assert_eq!(
            versions_recentes(&r)
                .iter()
                .map(|v| v.numero)
                .collect::<Vec<_>>(),
            vec![4, 3, 1]
        );
    }

    #[test]
    fn l_arbre_met_les_parents_avant_les_enfants_et_garde_tout() {
        let bloc = el("b", "bloc", None, 0, None);
        let comp = el("c", "competence", Some(bloc.id), 0, None);
        let item2 = el("i2", "item", Some(comp.id), 2, Some("fra"));
        let item1 = el("i1", "item", Some(comp.id), 1, Some("fra"));
        let orphelin = el("o", "item", Some(Uuid::from_u128(999_999)), 5, None);
        let a = arbre(&[
            item2.clone(),
            orphelin.clone(),
            comp.clone(),
            item1.clone(),
            bloc.clone(),
        ]);
        let codes: Vec<(&str, usize)> = a
            .iter()
            .map(|l| (l.element.code.as_str(), l.profondeur))
            .collect();
        assert_eq!(
            codes,
            vec![("b", 0), ("c", 1), ("i1", 2), ("i2", 2), ("o", 0)]
        );
    }

    #[test]
    fn une_boucle_de_parents_ne_perd_aucun_element() {
        let mut a = el("a", "bloc", None, 0, None);
        let mut b = el("b", "bloc", None, 0, None);
        a.parent_id = Some(b.id);
        b.parent_id = Some(a.id);
        let moi = {
            let mut c = el("c", "bloc", None, 0, None);
            c.parent_id = Some(c.id);
            c
        };
        let v = arbre(&[a, b, moi]);
        assert_eq!(v.len(), 3);
    }

    #[test]
    fn l_ajout_d_un_element_refuse_ce_que_le_serveur_refuserait() {
        let existant = el("c1", "competence", None, 0, None);
        let ex = [existant.clone()];
        assert!(verifier_element("item", "c1", "Lire", "", "fra", "", &ex)
            .unwrap_err()
            .code
            .unwrap()
            .contains("déjà"));
        assert!(verifier_element("inconnu", "x", "Lire", "", "", "", &ex)
            .unwrap_err()
            .nature
            .is_some());
        assert!(
            verifier_element("item", "x", "Lire", "", "", "", &ex)
                .unwrap_err()
                .composante
                .is_some(),
            "un item porte une composante"
        );
        assert!(
            verifier_element("competence", "x", "Lire", "", "", "", &ex).is_ok(),
            "une compétence n'en a pas besoin"
        );
        let e = verifier_element(
            "item",
            "x",
            "Lire",
            "",
            "fra",
            &Uuid::from_u128(424_242).to_string(),
            &ex,
        )
        .unwrap_err();
        assert!(e.parent.is_some(), "parent absent de la version");
        let ok = verifier_element(
            "item",
            " x ",
            " Lire ",
            " Pour la famille ",
            "fra",
            &existant.id.to_string(),
            &ex,
        )
        .unwrap();
        assert_eq!(ok.code, "x");
        assert_eq!(ok.parent_id, Some(existant.id));
        assert_eq!(ok.libelle_famille.as_deref(), Some("Pour la famille"));
        assert_eq!(
            verifier_element("bloc", "y", "B", "  ", "", "", &ex)
                .unwrap()
                .libelle_famille,
            None
        );
    }

    #[test]
    fn les_obstacles_a_la_publication_sont_dits_a_l_avance() {
        let d = |elements: Vec<ElementDto>, etat: &str| VersionDetailDto {
            peut_adapter: false,
            referentiel_id: id(),
            version: version(etat, 1),
            elements,
        };
        assert!(obstacles_publication(&d(vec![], "brouillon"))[0].contains("vide"));
        let sans = el("i", "item", None, 0, None);
        let o = obstacles_publication(&d(vec![sans.clone()], "brouillon"));
        assert_eq!(o.len(), 1);
        assert!(o[0].contains("1 item(s) sans composante") && o[0].contains('i'));
        let mut retire = sans;
        retire.retire_le = Some(chrono::Utc::now());
        assert!(
            obstacles_publication(&d(vec![retire], "brouillon"))[0].contains("vide"),
            "un élément retiré ne compte pas"
        );
        assert!(obstacles_publication(&d(
            vec![el("i", "item", None, 0, Some("fra"))],
            "brouillon"
        ))
        .is_empty());
        assert!(
            obstacles_publication(&d(vec![], "publiee")).is_empty(),
            "seul un brouillon se publie"
        );
    }

    #[test]
    fn supprimer_dans_un_brouillon_retirer_dans_une_version_publiee() {
        let e = el("c", "competence", None, 0, None);
        let d = |etat: &str| VersionDetailDto {
            peut_adapter: false,
            referentiel_id: id(),
            version: version(etat, 1),
            elements: vec![],
        };
        assert_eq!(geste_element(&d("brouillon"), &e), GesteElement::Supprimer);
        let enfant = el("e", "item", Some(e.id), 0, Some("fra"));
        let mut avec = d("brouillon");
        avec.elements = vec![e.clone(), enfant];
        assert_eq!(
            geste_element(&avec, &e),
            GesteElement::Aucun,
            "il a des enfants"
        );
        assert_eq!(geste_element(&d("publiee"), &e), GesteElement::Retirer);
        assert_eq!(
            geste_element(&d("retiree"), &e),
            GesteElement::Aucun,
            "une version retirée ne change plus"
        );
        let mut r = e;
        r.retire_le = Some(chrono::Utc::now());
        assert_eq!(
            geste_element(&d("publiee"), &r),
            GesteElement::Aucun,
            "déjà retiré"
        );
    }

    #[test]
    fn parents_possibles_exclut_items_et_retires() {
        let b = el("b", "bloc", None, 0, None);
        let mut r = el("r", "competence", None, 1, None);
        r.retire_le = Some(chrono::Utc::now());
        let i = el("i", "item", Some(b.id), 0, Some("fra"));
        let p = parents_possibles(&[b.clone(), r, i]);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].1, "À la racine");
        assert_eq!(p[1].0, b.id.to_string());
    }

    #[test]
    fn en_troisieme_le_mode_positionnements_seuls_n_est_pas_propose() {
        assert!(
            niveau_de_troisieme("3EME")
                && niveau_de_troisieme(" 3E")
                && !niveau_de_troisieme("4EME")
        );
        assert_eq!(modes_proposes("3EME").len(), 2);
        assert_eq!(modes_proposes("6EME").len(), 3);
        let (a, n) = (id(), id());
        let e = verifier_reglage(
            a,
            n,
            "3EME",
            &SaisieReglage {
                mode: "positionnements",
                echelle: "maitrise",
                methode: "meilleur",
                seuil: "2",
                ouverture: "30",
            },
        )
        .unwrap_err();
        assert!(e.mode.is_some());
        assert!(verifier_reglage(
            a,
            n,
            "6EME",
            &SaisieReglage {
                mode: "positionnements",
                echelle: "maitrise",
                methode: "meilleur",
                seuil: "2",
                ouverture: "30"
            }
        )
        .is_ok());
    }

    #[test]
    fn le_reglage_est_borne_comme_le_serveur() {
        let (a, n) = (id(), id());
        let ok = verifier_reglage(
            a,
            n,
            "6EME",
            &SaisieReglage {
                mode: "notes",
                echelle: "maitrise",
                methode: "plus_recent",
                seuil: " 3 ",
                ouverture: "0",
            },
        )
        .unwrap();
        assert_eq!(
            (ok.seuil_elements, ok.ouverture_bilan_jours),
            (Some(3), Some(0))
        );
        for (seuil, ouv) in [
            ("0", "30"),
            ("11", "30"),
            ("x", "30"),
            ("2", "121"),
            ("2", "-1"),
            ("2", ""),
        ] {
            let e = verifier_reglage(
                a,
                n,
                "6EME",
                &SaisieReglage {
                    mode: "notes",
                    echelle: "maitrise",
                    methode: "plus_recent",
                    seuil,
                    ouverture: ouv,
                },
            )
            .unwrap_err();
            assert!(e.seuil.is_some() || e.ouverture.is_some(), "{seuil}/{ouv}");
        }
        let e = verifier_reglage(
            a,
            n,
            "6EME",
            &SaisieReglage {
                mode: "?",
                echelle: "?",
                methode: "?",
                seuil: "2",
                ouverture: "30",
            },
        )
        .unwrap_err();
        assert!(e.mode.is_some() && e.echelle.is_some() && e.methode.is_some());
    }

    #[test]
    fn les_libelles_couvrent_toutes_les_valeurs_connues() {
        for m in MODES {
            assert_ne!(libelle_mode(m), "Mode inconnu", "{m}");
        }
        for e in ECHELLES {
            assert_ne!(libelle_echelle(e), "Échelle inconnue", "{e}");
        }
        for m in METHODES {
            assert_ne!(libelle_methode(m), "Méthode inconnue", "{m}");
        }
        for n in NATURES {
            assert_ne!(libelle_nature(n), "Élément", "{n}");
        }
        for e in ["brouillon", "publiee", "retiree"] {
            assert_ne!(libelle_etat(e), "État inconnu", "{e}");
        }
    }

    #[test]
    fn la_phrase_d_un_parametre_dit_s_il_est_fige() {
        let mut p = ParametreDto {
            annee_id: id(),
            niveau_id: id(),
            mode: "les_deux".into(),
            echelle_code: "atteinte".into(),
            methode_synthese: "meilleur".into(),
            seuil_elements: 3,
            ouverture_bilan_jours: 15,
            fige: false,
            version: 1,
        };
        assert!(!phrase_parametre(&p).contains("figé"));
        p.fige = true;
        let s = phrase_parametre(&p);
        assert!(
            s.ends_with("figé")
                && s.contains("Notes et positionnements")
                && s.contains("15 jour(s)"),
            "{s}"
        );
    }

    #[test]
    fn la_phrase_d_un_element_ne_depend_pas_de_la_couleur() {
        let mut e = el("c1", "competence", None, 0, None);
        e.retire_le = Some(chrono::Utc::now());
        let s = phrase_element(&LigneArbre {
            element: e,
            profondeur: 1,
        });
        assert!(
            s.starts_with("Compétence c1, niveau 2") && s.ends_with("retiré"),
            "{s}"
        );
    }

    #[test]
    fn l_echelle_propre_d_un_element_se_lit_en_mots() {
        assert_eq!(libelle_echelle_element(None), "Échelle de l'année");
        assert_eq!(
            libelle_echelle_element(Some("cecrl")),
            "CECRL (langues vivantes)"
        );
        assert_eq!(libelle_echelle_element(Some("zzz")), "Échelle inconnue");
        let codes: Vec<String> = options_echelles_element()
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        assert_eq!(codes, ["", "cecrl", "lsl", "acquis"]);
    }

    #[test]
    fn un_bloc_ou_un_element_retire_n_a_pas_d_echelle_propre() {
        let mut e = ElementDto {
            id: Uuid::from_u128(1),
            parent_id: None,
            nature: "item".into(),
            code: "E1".into(),
            libelle_officiel: "Élément".into(),
            libelle_famille: None,
            composante: None,
            adapte: false,
            ordre: 0,
            retire_le: None,
            niveaux: vec![],
        };
        assert!(echelle_reglable(&e));
        e.nature = "bloc".into();
        assert!(!echelle_reglable(&e));
        e.nature = "item".into();
        e.retire_le = Some(chrono::Utc::now());
        assert!(!echelle_reglable(&e));
    }

    #[test]
    fn le_collage_verifie_les_parents_et_les_doublons() {
        let ok = lignes_import("bloc;B1;Préparer\ncompétence;C11;Analyser;B1\n", &[]).unwrap();
        assert_eq!(
            (ok.len(), ok[1].nature.as_str(), ok[1].parent_code.as_str()),
            (2, "competence", "B1")
        );
        assert!(lignes_import("competence;C11;Analyser;B9", &[])
            .unwrap_err()
            .starts_with("Ligne 1"));
        assert!(lignes_import("bloc;B1;a\nbloc;B1;b", &[])
            .unwrap_err()
            .starts_with("Ligne 2"));
        assert!(lignes_import("  \n", &[]).is_err());
    }
}
