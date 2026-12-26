//! Lecteur des exports XML de SIECLE BEE (FX-02, lot X5) — **logique pure**.
//!
//! Lit `ElevesSansAdresses.xml` (ou `ElevesAvecAdresses.xml`) et, si fourni,
//! `ResponsablesAvecAdresses.xml`, et produit des élèves normalisés, un **rapport** lisible et
//! des lignes au format `scolia_eleves_v1` que le moteur d'import existant prévisualise,
//! rejette ligne à ligne et applique sans jamais écraser un élève présent.
//!
//! **Statut `Experimental` (R-X5, D-14).** Le schéma exact n'a pas été vérifié sur des fichiers
//! réels : le lecteur est volontairement **tolérant sur la forme** (champ en attribut ou en
//! balise, structure de l'élève en balise ou dans `STRUCTURES_ELEVE`) mais **ne devine pas le
//! sens** : une valeur non reconnue est signalée dans le rapport, jamais inventée. Les codes
//! de régime (`CODE_REGIME`) suivent la nomenclature nationale. Les codes de parenté (10 père,
//! 20 mère, 30 tuteur) sont une hypothèse annoncée dans le rapport.
//!
//! Sécurité : `roxmltree` refuse toute DTD (pas d'entités externes ni d'expansion), le nombre
//! de nœuds est borné, le NUMEN et les adresses ne sont jamais lus. Aucun message d'erreur ne
//! contient de nom, de prénom, d'INE ni de date de naissance (seul l'identifiant interne
//! `ELEVE_ID` de SIECLE est cité pour retrouver la ligne).

use std::collections::{BTreeMap, HashMap, HashSet};

use roxmltree::{Document, Node, ParsingOptions};

/// Nombre maximal de nœuds XML acceptés par fichier.
pub const NOEUDS_MAX: u32 = 2_000_000;
/// Nombre maximal d'avertissements détaillés conservés (le compte reste exact).
pub const AVERTISSEMENTS_MAX: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurSiecle {
    /// XML mal formé, DTD présente ou fichier trop complexe.
    XmlInvalide(String),
    /// Le fichier est du XML valide mais n'est pas l'export attendu.
    FichierInattendu(String),
    /// Encodage déclaré non géré.
    Encodage(String),
}

impl std::fmt::Display for ErreurSiecle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::XmlInvalide(m) | Self::FichierInattendu(m) | Self::Encodage(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for ErreurSiecle {}

/// Fichiers déposés (déjà décodés en texte, voir [`decoder_xml`]).
#[derive(Debug, Clone, Copy)]
pub struct FichiersSiecle<'a> {
    pub eleves: &'a str,
    pub responsables: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponsableSiecle {
    pub nom: String,
    pub prenom: Option<String>,
    pub email: Option<String>,
    pub telephone: Option<String>,
    /// `mere`, `pere`, `tuteur` ou `autre`.
    pub lien: String,
    /// `RESP_LEGAL` vaut 1 ou 2. Faux pour toute autre valeur, absente comprise : le doute ne
    /// donne aucun droit (PA-10).
    pub legal: bool,
    /// `RESP_LEGAL` absent, inconnu ou contradictoire : à vérifier sur la fiche de l'élève.
    pub legal_a_verifier: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EleveSiecle {
    /// Identifiant interne SIECLE (`ELEVE_ID`).
    pub eleve_id: String,
    pub ine: Option<String>,
    pub nom: String,
    pub prenom: String,
    /// Telle que dans le fichier (`JJ/MM/AAAA`), relue par le moteur d'import.
    pub date_naissance: String,
    /// `M` ou `F`.
    pub sexe: Option<String>,
    pub division: Option<String>,
    /// `externe`, `demi_pension` ou `interne` (depuis `CODE_REGIME`).
    pub regime: Option<String>,
    pub responsables: Vec<ResponsableSiecle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Avertissement {
    /// Code stable (pour filtrer à l'écran) : `sans_ine`, `sans_division`, `sexe_inconnu`…
    pub code: &'static str,
    pub message: String,
    /// `ELEVE_ID` concerné quand il y en a un.
    pub eleve_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RapportSiecle {
    pub uai: Option<String>,
    /// Millésime de début de l'année scolaire du fichier (2026 pour 2026-2027).
    pub annee: Option<i32>,
    pub nb_eleves_lus: usize,
    pub nb_sortis_ignores: usize,
    pub nb_doublons_ignores: usize,
    pub nb_sans_ine: usize,
    pub nb_sans_division: usize,
    pub nb_sans_responsable: usize,
    pub nb_responsables_lus: usize,
    pub nb_liens_orphelins: usize,
    pub nb_responsables_en_trop: usize,
    pub nb_pere: usize,
    pub nb_mere: usize,
    pub nb_tuteur: usize,
    pub nb_autre: usize,
    /// Responsables repris sans autorité parentale ni droits (dont ceux à vérifier).
    pub nb_non_legaux: usize,
    pub nb_legal_a_verifier: usize,
    /// Aucune donnée n'est signalée sans être comptée : `nb_avertissements` est exact même
    /// quand `avertissements` est tronqué à [`AVERTISSEMENTS_MAX`].
    pub nb_avertissements: usize,
    pub avertissements: Vec<Avertissement>,
    /// Notes méthodologiques (hypothèses, champs non repris) toujours affichées.
    pub notes: Vec<String>,
}

impl RapportSiecle {
    fn avertir(&mut self, code: &'static str, message: String, eleve_id: Option<&str>) {
        self.nb_avertissements += 1;
        if self.avertissements.len() < AVERTISSEMENTS_MAX {
            self.avertissements.push(Avertissement {
                code,
                message,
                eleve_id: eleve_id.map(str::to_string),
            });
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LectureSiecle {
    pub eleves: Vec<EleveSiecle>,
    pub rapport: RapportSiecle,
}

// ---------------------------------------------------------------------------------------
// Décodage
// ---------------------------------------------------------------------------------------

/// Décode les octets d'un export : UTF-8 (BOM toléré), ou ISO-8859-1 / windows-1252 /
/// ISO-8859-15 selon la déclaration `<?xml … encoding="…"?>`. Rien n'est deviné : un autre
/// encodage déclaré est refusé, de même qu'une déclaration démentie par le contenu (BOM UTF-8
/// ou texte accentué en UTF-8 annoncé comme latin), qui donnerait des noms illisibles.
pub fn decoder_xml(octets: &[u8]) -> Result<String, ErreurSiecle> {
    if matches!(
        octets,
        [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] | [b'<', 0, ..] | [0, b'<', ..]
    ) {
        return Err(ErreurSiecle::Encodage(
            "encodage UTF-16 non pris en charge (UTF-8, ISO-8859-1, windows-1252, ISO-8859-15)"
                .into(),
        ));
    }
    let avec_bom = octets.starts_with(&[0xEF, 0xBB, 0xBF]);
    let sans_bom = if avec_bom { &octets[3..] } else { octets };
    let declare = encodage_declare(sans_bom).unwrap_or_else(|| "utf-8".to_string());
    match declare.as_str() {
        "utf-8" | "utf8" => String::from_utf8(sans_bom.to_vec())
            .map_err(|_| ErreurSiecle::Encodage("le fichier n'est pas de l'UTF-8 valide".into())),
        "iso-8859-1" | "latin1" | "windows-1252" | "cp1252" | "iso-8859-15" => {
            if avec_bom || (!sans_bom.is_ascii() && std::str::from_utf8(sans_bom).is_ok()) {
                return Err(ErreurSiecle::Encodage(format!(
                    "le fichier annonce « {declare} » mais il est en UTF-8 : il a été modifié \
                     après l'export, déposez le fichier d'origine"
                )));
            }
            Ok(sans_bom
                .iter()
                .map(|&b| cp1252(b, declare == "iso-8859-15"))
                .collect())
        }
        autre => Err(ErreurSiecle::Encodage(format!(
            "encodage « {autre} » non pris en charge (UTF-8, ISO-8859-1, windows-1252, ISO-8859-15)"
        ))),
    }
}

/// Valeur de `encoding` dans la déclaration XML (espaces admis autour du `=`), en minuscules.
fn encodage_declare(octets: &[u8]) -> Option<String> {
    let debut = &octets[..octets.len().min(200)];
    let entete: String = debut
        .iter()
        .map(|&b| if b.is_ascii() { b as char } else { '?' })
        .collect();
    let declaration = entete.strip_prefix("<?xml")?;
    let declaration = &declaration[..declaration.find("?>").unwrap_or(declaration.len())];
    let reste = &declaration[declaration.find("encoding")? + "encoding".len()..];
    let reste = reste.trim_start().strip_prefix('=')?.trim_start();
    let q = reste.chars().next().filter(|q| matches!(q, '"' | '\''))?;
    let fin = reste[1..].find(q)?;
    Some(reste[1..1 + fin].to_ascii_lowercase())
}

fn cp1252(b: u8, iso15: bool) -> char {
    if iso15 {
        match b {
            0xA4 => return '€',
            0xA6 => return 'Š',
            0xA8 => return 'š',
            0xB4 => return 'Ž',
            0xB8 => return 'ž',
            0xBC => return 'Œ',
            0xBD => return 'œ',
            0xBE => return 'Ÿ',
            _ => {}
        }
    }
    match b {
        0x80 => '€',
        0x82 => '‚',
        0x83 => 'ƒ',
        0x84 => '„',
        0x85 => '…',
        0x86 => '†',
        0x87 => '‡',
        0x88 => 'ˆ',
        0x89 => '‰',
        0x8A => 'Š',
        0x8B => '‹',
        0x8C => 'Œ',
        0x8E => 'Ž',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        0x98 => '˜',
        0x99 => '™',
        0x9A => 'š',
        0x9B => '›',
        0x9C => 'œ',
        0x9E => 'ž',
        0x9F => 'Ÿ',
        _ => b as char,
    }
}

// ---------------------------------------------------------------------------------------
// Lecture XML
// ---------------------------------------------------------------------------------------

pub(crate) fn analyser(contenu: &str) -> Result<Document<'_>, ErreurSiecle> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: NOEUDS_MAX,
    };
    // Borne la profondeur avant l'analyseur, qui est récursif.
    crate::xml_sur::verifier_forme(contenu)
        .map_err(|m| ErreurSiecle::XmlInvalide(format!("XML refusé : {m}")))?;
    Document::parse_with_options(contenu, options).map_err(|e| {
        ErreurSiecle::XmlInvalide(format!(
            "XML illisible (ligne {}) : {}",
            e.pos().row,
            // Le message de la bibliothèque ne cite que la structure, jamais le contenu.
            e
        ))
    })
}

pub(crate) fn nom_est(n: &Node, nom: &str) -> bool {
    n.is_element() && n.tag_name().name() == nom
}

/// Valeur d'un champ porté par une balise enfant **ou** un attribut (forme tolérée).
pub(crate) fn champ(n: &Node, nom: &str) -> Option<String> {
    let v = n
        .children()
        .find(|c| nom_est(c, nom))
        .and_then(|c| c.text().map(str::to_string))
        .or_else(|| n.attribute(nom).map(str::to_string))?;
    let v = v.trim();
    (!v.is_empty()).then(|| v.to_string())
}

pub(crate) fn premier_texte(doc: &Document, nom: &str) -> Option<String> {
    doc.descendants()
        .find(|n| nom_est(n, nom))
        .and_then(|n| n.text())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

pub(crate) fn millesime(libelle: &str) -> Option<i32> {
    // « 2026 », « 2026-2027 », « 2026/2027 » → 2026.
    let debut: String = libelle.chars().take_while(char::is_ascii_digit).collect();
    let a: i32 = debut.parse().ok()?;
    (1990..=2100).contains(&a).then_some(a)
}

fn sexe(code: &str) -> Option<String> {
    match code.trim().to_uppercase().as_str() {
        "1" | "M" => Some("M".into()),
        "2" | "F" => Some("F".into()),
        _ => None,
    }
}

fn lien_parente(code: Option<&str>) -> &'static str {
    match code.map(|c| c.trim().to_uppercase()).as_deref() {
        Some("10") | Some("PERE") | Some("PÈRE") => "pere",
        Some("20") | Some("MERE") | Some("MÈRE") => "mere",
        Some("30") | Some("TUTEUR") | Some("TUTRICE") => "tuteur",
        _ => "autre",
    }
}

fn nettoyer_ine(brut: &str) -> String {
    brut.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase()
}

/// Code établissement : `UAJ` dans les fichiers nationaux, `UAI` toléré.
fn uai_de(doc: &Document) -> Option<String> {
    premier_texte(doc, "UAJ")
        .or_else(|| premier_texte(doc, "UAI"))
        .map(|u| u.to_uppercase())
}

fn annee_de(doc: &Document) -> Option<i32> {
    premier_texte(doc, "ANNEE_SCOLAIRE").and_then(|a| millesime(&a))
}

fn nom_eleve(n: &Node) -> Option<String> {
    champ(n, "NOM_DE_FAMILLE")
        .or_else(|| champ(n, "NOM_USAGE"))
        .or_else(|| champ(n, "NOM"))
}

fn prenom_eleve(n: &Node) -> Option<String> {
    champ(n, "PRENOM").or_else(|| champ(n, "PRENOM_1"))
}

struct Personne {
    nom: String,
    prenom: Option<String>,
    email: Option<String>,
    telephone: Option<String>,
}

/// Lit les élèves (et, si fourni, leurs responsables) : voir le module pour les garanties.
pub fn lire(f: &FichiersSiecle) -> Result<LectureSiecle, ErreurSiecle> {
    let mut rapport = RapportSiecle::default();
    rapport.notes.push(
        "Lecteur expérimental : le schéma n'a pas encore été confirmé sur des fichiers réels \
         de plusieurs établissements. Relisez l'aperçu avant de valider."
            .into(),
    );
    rapport.notes.push("Les adresses et le NUMEN ne sont jamais lus.".into());

    let doc = analyser(f.eleves)?;
    rapport.uai = uai_de(&doc);
    rapport.annee = annee_de(&doc);

    // Divisions : élève → code de division. Un groupe (autre type que D) n'est pas une classe ;
    // une structure sans type n'est retenue qu'à défaut de type D.
    let mut divisions: HashMap<String, String> = HashMap::new();
    let mut divisions_typees: HashSet<String> = HashSet::new();
    for se in doc.descendants().filter(|n| nom_est(n, "STRUCTURES_ELEVE")) {
        let Some(id) = champ(&se, "ELEVE_ID") else {
            continue;
        };
        for s in se.children().filter(|n| nom_est(n, "STRUCTURE")) {
            let Some(code) = champ(&s, "CODE_STRUCTURE") else {
                continue;
            };
            match champ(&s, "TYPE_STRUCTURE") {
                Some(t) if t.eq_ignore_ascii_case("D") => {
                    divisions_typees.insert(id.clone());
                    divisions.insert(id.clone(), code);
                }
                None if !divisions_typees.contains(&id) => {
                    divisions.insert(id.clone(), code);
                }
                _ => {}
            }
        }
    }

    let noeuds: Vec<Node> = doc.descendants().filter(|n| nom_est(n, "ELEVE")).collect();
    if noeuds.is_empty() {
        return Err(ErreurSiecle::FichierInattendu(
            "aucun élève trouvé : ce fichier est-il bien ElevesSansAdresses.xml (export SIECLE BEE) ?"
                .into(),
        ));
    }

    let mut eleves: Vec<EleveSiecle> = Vec::new();
    let mut vus: HashSet<String> = HashSet::new();
    for n in noeuds {
        rapport.nb_eleves_lus += 1;
        let Some(eleve_id) = champ(&n, "ELEVE_ID") else {
            rapport.avertir(
                "sans_identifiant",
                "un élève du fichier n'a pas d'ELEVE_ID : ignoré".into(),
                None,
            );
            continue;
        };
        if champ(&n, "DATE_SORTIE").is_some() {
            rapport.nb_sortis_ignores += 1;
            continue;
        }
        if !vus.insert(eleve_id.clone()) {
            rapport.nb_doublons_ignores += 1;
            rapport.avertir(
                "doublon_fichier",
                "ELEVE_ID présent plusieurs fois dans le fichier : seule la première occurrence est reprise".into(),
                Some(&eleve_id),
            );
            continue;
        }
        let nom = nom_eleve(&n);
        let prenom = prenom_eleve(&n);
        let naissance = champ(&n, "DATE_NAISS");
        let (Some(nom), Some(prenom), Some(date_naissance)) = (nom, prenom, naissance) else {
            rapport.avertir(
                "identite_incomplete",
                "nom, prénom ou date de naissance manquant : la ligne sera rejetée à l'aperçu"
                    .into(),
                Some(&eleve_id),
            );
            // On la transmet quand même (champs vides) pour que le rejet apparaisse dans l'aperçu.
            eleves.push(EleveSiecle {
                eleve_id: eleve_id.clone(),
                ine: champ(&n, "ID_NATIONAL").map(|i| nettoyer_ine(&i)),
                nom: nom_eleve(&n).unwrap_or_default(),
                prenom: prenom_eleve(&n).unwrap_or_default(),
                date_naissance: champ(&n, "DATE_NAISS").unwrap_or_default(),
                sexe: None,
                division: divisions.get(&eleve_id).cloned(),
                regime: None,
                responsables: Vec::new(),
            });
            continue;
        };
        let ine = champ(&n, "ID_NATIONAL").map(|i| nettoyer_ine(&i));
        if ine.is_none() {
            rapport.nb_sans_ine += 1;
        }
        let sexe_lu = champ(&n, "CODE_SEXE");
        let sexe_n = sexe_lu.as_deref().and_then(sexe);
        if sexe_lu.is_some() && sexe_n.is_none() {
            rapport.avertir(
                "sexe_inconnu",
                "code sexe non reconnu : non repris".into(),
                Some(&eleve_id),
            );
        }
        let division = divisions
            .get(&eleve_id)
            .cloned()
            .or_else(|| champ(&n, "CODE_STRUCTURE"))
            .or_else(|| champ(&n, "CODE_DIVISION"));
        if division.is_none() {
            rapport.nb_sans_division += 1;
        }
        // Codes de la nomenclature nationale (BCN), un caractère.
        let regime = match champ(&n, "CODE_REGIME").as_deref() {
            None => None,
            Some("0" | "1") => Some("externe"),
            Some("2" | "6") => Some("demi_pension"),
            Some("3" | "5") => Some("interne"),
            Some("4") => {
                // Inscrit à l'internat sans y dormir : les repas sont le seul service repris.
                rapport.avertir(
                    "regime_a_verifier",
                    "interne externé : repris en demi-pension, à vérifier".into(),
                    Some(&eleve_id),
                );
                Some("demi_pension")
            }
            Some(_) => {
                rapport.avertir(
                    "regime_inconnu",
                    "code de régime non reconnu : non repris".into(),
                    Some(&eleve_id),
                );
                None
            }
        }
        .map(str::to_string);
        eleves.push(EleveSiecle {
            eleve_id,
            ine,
            nom,
            prenom,
            date_naissance,
            sexe: sexe_n,
            division,
            regime,
            responsables: Vec::new(),
        });
    }
    if rapport.nb_sans_ine > 0 {
        rapport.avertir(
            "sans_ine",
            format!(
                "{} élève(s) sans INE : rapprochés par nom, prénom et date de naissance seulement",
                rapport.nb_sans_ine
            ),
            None,
        );
    }
    if rapport.nb_sans_division > 0 {
        rapport.avertir(
            "sans_division",
            format!(
                "{} élève(s) sans division dans le fichier : aucune classe proposée",
                rapport.nb_sans_division
            ),
            None,
        );
    }

    if let Some(contenu) = f.responsables {
        attacher_responsables(contenu, &mut eleves, &mut rapport)?;
    }
    rapport.nb_sans_responsable = eleves
        .iter()
        .filter(|e| e.responsables.is_empty() && !e.nom.is_empty())
        .count();
    Ok(LectureSiecle { eleves, rapport })
}

fn attacher_responsables(
    contenu: &str,
    eleves: &mut [EleveSiecle],
    rapport: &mut RapportSiecle,
) -> Result<(), ErreurSiecle> {
    let doc = analyser(contenu)?;
    if let (Some(u), Some(u2)) = (&rapport.uai, uai_de(&doc)) {
        if !u.eq_ignore_ascii_case(&u2) {
            return Err(ErreurSiecle::FichierInattendu(
                "le fichier des responsables porte une UAI différente de celle des élèves".into(),
            ));
        }
    }
    // Les identifiants SIECLE survivent d'une année à l'autre : des responsables périmés se
    // rattacheraient sans erreur, avec leurs anciens droits.
    if let (Some(a), Some(a2)) = (rapport.annee, annee_de(&doc)) {
        if a != a2 {
            return Err(ErreurSiecle::FichierInattendu(
                "le fichier des responsables n'est pas de la même année scolaire que celui des élèves"
                    .into(),
            ));
        }
    }
    let mut personnes: HashMap<String, Personne> = HashMap::new();
    for n in doc
        .descendants()
        .filter(|n| nom_est(n, "PERSONNE") || nom_est(n, "RESPONSABLE"))
    {
        let Some(id) = champ(&n, "PERSONNE_ID").or_else(|| champ(&n, "RESPONSABLE_ID")) else {
            continue;
        };
        let Some(nom) = champ(&n, "NOM_USAGE")
            .or_else(|| champ(&n, "NOM_DE_FAMILLE"))
            .or_else(|| champ(&n, "NOM_NAISSANCE"))
            .or_else(|| champ(&n, "NOM"))
        else {
            continue;
        };
        personnes.insert(
            id,
            Personne {
                nom,
                prenom: champ(&n, "PRENOM"),
                email: champ(&n, "MEL").map(|m| m.to_lowercase()),
                telephone: champ(&n, "TEL_PORTABLE")
                    .or_else(|| champ(&n, "TEL_PERSONNEL"))
                    .or_else(|| champ(&n, "TEL_PROFESSIONNEL")),
            },
        );
    }
    if personnes.is_empty() {
        return Err(ErreurSiecle::FichierInattendu(
            "aucun responsable trouvé : ce fichier est-il bien ResponsablesAvecAdresses.xml ?"
                .into(),
        ));
    }
    rapport.nb_responsables_lus = personnes.len();

    // Liens : élément portant à la fois un élève et une personne (hors les fiches elles-mêmes).
    let mut par_eleve: BTreeMap<String, Vec<(u8, usize, String, ResponsableSiecle)>> =
        BTreeMap::new();
    let mut ordre = 0usize;
    // (élève, personne) → rang dans la liste de l'élève : retrouver un doublon sans la parcourir.
    let mut deja_lies: HashMap<(String, String), usize> = HashMap::new();
    for n in doc.descendants().filter(|n| {
        n.is_element()
            && !nom_est(n, "PERSONNE")
            && !nom_est(n, "RESPONSABLE")
            && !nom_est(n, "ELEVE")
    }) {
        let (Some(eid), Some(pid)) = (
            champ(&n, "ELEVE_ID"),
            champ(&n, "PERSONNE_ID").or_else(|| champ(&n, "RESPONSABLE_ID")),
        ) else {
            continue;
        };
        let Some(p) = personnes.get(&pid) else {
            rapport.nb_liens_orphelins += 1;
            rapport.avertir(
                "lien_orphelin",
                "lien vers un responsable absent du fichier : ignoré".into(),
                Some(&eid),
            );
            continue;
        };
        // PA-10 : seules les valeurs 1 et 2 ouvrent des droits ; 0 est « non légal », tout le
        // reste (absent compris) l'est aussi, et se signale.
        let (rang, a_verifier) = match champ(&n, "RESP_LEGAL").as_deref() {
            Some("1") => (1u8, false),
            Some("2") => (2, false),
            Some("0") => (9, false),
            _ => (9, true),
        };
        ordre += 1;
        let lien = lien_parente(champ(&n, "CODE_PARENTE").as_deref());
        let cle = (eid.clone(), pid.clone());
        let liens_eleve = par_eleve.entry(eid).or_default();
        // Même responsable cité deux fois : au moindre droit si les deux lignes divergent.
        if let Some(&i) = deja_lies.get(&cle) {
            let deja = &mut liens_eleve[i];
            if deja.3.legal != (rang != 9) {
                deja.0 = 9;
                deja.3.legal = false;
                deja.3.legal_a_verifier = true;
            }
            continue;
        }
        deja_lies.insert(cle, liens_eleve.len());
        liens_eleve.push((
            rang,
            ordre,
            pid.clone(),
            ResponsableSiecle {
                nom: p.nom.clone(),
                prenom: p.prenom.clone(),
                email: p.email.clone(),
                telephone: p.telephone.clone(),
                lien: lien.into(),
                legal: rang != 9,
                legal_a_verifier: a_verifier,
            },
        ));
    }
    for e in eleves.iter_mut() {
        let Some(mut liens) = par_eleve.remove(&e.eleve_id) else {
            continue;
        };
        liens.sort_by_key(|(r, o, _, _)| (*r, *o));
        if liens.len() > 2 {
            rapport.nb_responsables_en_trop += liens.len() - 2;
            rapport.avertir(
                "responsables_en_trop",
                format!(
                    "{} responsables : seuls les deux premiers (légaux d'abord) sont repris",
                    liens.len()
                ),
                Some(&e.eleve_id),
            );
        }
        for (_, _, _, r) in liens.into_iter().take(2) {
            if !r.legal {
                rapport.nb_non_legaux += 1;
            }
            if r.legal_a_verifier {
                rapport.nb_legal_a_verifier += 1;
                rapport.avertir(
                    "responsable_legal_a_verifier",
                    format!(
                        "{} {} : responsable {} {} repris sans aucun droit (« responsable légal » \
                         absent, inconnu ou contradictoire dans SIECLE) : à vérifier",
                        e.nom,
                        e.prenom,
                        r.nom,
                        r.prenom.as_deref().unwrap_or_default()
                    ),
                    Some(&e.eleve_id),
                );
            }
            match r.lien.as_str() {
                "pere" => rapport.nb_pere += 1,
                "mere" => rapport.nb_mere += 1,
                "tuteur" => rapport.nb_tuteur += 1,
                _ => rapport.nb_autre += 1,
            }
            e.responsables.push(r);
        }
    }
    if !par_eleve.is_empty() {
        let n: usize = par_eleve.values().map(Vec::len).sum();
        rapport.avertir(
            "responsables_sans_eleve_importe",
            format!(
                "{n} lien(s) vers des élèves absents du fichier des élèves (ou sortis) : ignorés"
            ),
            None,
        );
    }
    rapport.notes.push(
        "Liens de parenté lus par hypothèse (10 père, 20 mère, 30 tuteur, autres : « autre ») : \
         vérifiez la répartition annoncée avant de valider."
            .into(),
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Sortie vers le moteur d'import (format `scolia_eleves_v1`)
// ---------------------------------------------------------------------------------------

/// Colonnes produites, dans l'ordre (sous-ensemble de `ent_db::imports::COLONNES`).
pub const COLONNES_CSV: [&str; 19] = [
    "nom",
    "prenom",
    "date_naissance",
    "sexe",
    "ine",
    "classe",
    "regime",
    "resp1_nom",
    "resp1_prenom",
    "resp1_email",
    "resp1_telephone",
    "resp1_lien",
    "resp2_nom",
    "resp2_prenom",
    "resp2_email",
    "resp2_telephone",
    "resp2_lien",
    "resp1_legal",
    "resp2_legal",
];

fn cellule(v: &str) -> String {
    let v: String = v
        .chars()
        .map(|c| {
            if c == '\n' || c == '\r' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .collect();
    if v.contains(';') || v.contains('"') {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v
    }
}

/// CSV `scolia_eleves_v1` (séparateur `;`, en-tête) : une ligne par élève, dans l'ordre du fichier.
pub fn vers_csv_scolia(eleves: &[EleveSiecle]) -> String {
    let mut out = COLONNES_CSV.join(";");
    out.push('\n');
    for e in eleves {
        let mut c: Vec<String> = vec![
            e.nom.clone(),
            e.prenom.clone(),
            e.date_naissance.clone(),
            e.sexe.clone().unwrap_or_default(),
            e.ine.clone().unwrap_or_default(),
            e.division.clone().unwrap_or_default(),
            e.regime.clone().unwrap_or_default(),
        ];
        for i in 0..2 {
            match e.responsables.get(i) {
                Some(r) => {
                    c.push(r.nom.clone());
                    c.push(r.prenom.clone().unwrap_or_default());
                    c.push(r.email.clone().unwrap_or_default());
                    c.push(r.telephone.clone().unwrap_or_default());
                    c.push(r.lien.clone());
                }
                None => c.extend(std::iter::repeat_n(String::new(), 5)),
            }
        }
        for i in 0..2 {
            c.push(match e.responsables.get(i) {
                Some(r) if r.legal => "oui".into(),
                Some(_) => "non".into(),
                None => String::new(),
            });
        }
        out.push_str(&c.iter().map(|v| cellule(v)).collect::<Vec<_>>().join(";"));
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------------------------------
// Garde-fous d'identité du fichier (R-X5, R-X6)
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusIdentite {
    /// Le fichier porte l'UAI d'un autre établissement : refus définitif, rien n'est lu.
    UaiEtrangere,
    UaiMalFormee,
}

/// Compare l'UAI du fichier aux sites de l'établissement. `uai_sites` vide : contrôle
/// impossible (UAI non renseignée), avertissement renvoyé à l'appelant par `Ok(false)`.
/// `Ok(true)` : UAI confirmée.
pub fn controler_uai(
    uai_fichier: Option<&str>,
    uai_sites: &[String],
) -> Result<bool, RefusIdentite> {
    let Some(u) = uai_fichier else {
        return Ok(false);
    };
    let u = u.trim().to_uppercase();
    let bien_formee = u.len() == 8
        && u.chars().take(7).all(|c| c.is_ascii_digit())
        && u.chars().nth(7).is_some_and(|c| c.is_ascii_uppercase());
    if !bien_formee {
        return Err(RefusIdentite::UaiMalFormee);
    }
    if uai_sites.is_empty() {
        return Ok(false);
    }
    if uai_sites.iter().any(|s| s.trim().eq_ignore_ascii_case(&u)) {
        Ok(true)
    } else {
        Err(RefusIdentite::UaiEtrangere)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ELEVES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<BEE_ELEVES VERSION="1">
 <PARAMETRES><UAI>0123456a</UAI><ANNEE_SCOLAIRE>2026</ANNEE_SCOLAIRE></PARAMETRES>
 <DONNEES>
  <ELEVES>
   <ELEVE ELEVE_ID="1"><ID_NATIONAL>12345678901</ID_NATIONAL><NOM_DE_FAMILLE>Martin</NOM_DE_FAMILLE><PRENOM>Léa</PRENOM><DATE_NAISS>03/04/2014</DATE_NAISS><CODE_SEXE>2</CODE_SEXE></ELEVE>
   <ELEVE ELEVE_ID="2"><NOM_DE_FAMILLE>Durand; fils</NOM_DE_FAMILLE><PRENOM>Tom</PRENOM><DATE_NAISS>05/06/2013</DATE_NAISS><CODE_SEXE>1</CODE_SEXE></ELEVE>
   <ELEVE ELEVE_ID="3"><NOM_DE_FAMILLE>Sorti</NOM_DE_FAMILLE><PRENOM>Max</PRENOM><DATE_NAISS>01/01/2013</DATE_NAISS><DATE_SORTIE>01/10/2026</DATE_SORTIE></ELEVE>
   <ELEVE ELEVE_ID="4"><NOM_DE_FAMILLE>Sans</NOM_DE_FAMILLE><PRENOM>Date</PRENOM></ELEVE>
   <ELEVE ELEVE_ID="1"><NOM_DE_FAMILLE>Martin</NOM_DE_FAMILLE><PRENOM>Léa</PRENOM><DATE_NAISS>03/04/2014</DATE_NAISS></ELEVE>
  </ELEVES>
  <STRUCTURES>
   <STRUCTURES_ELEVE ELEVE_ID="1"><STRUCTURE><CODE_STRUCTURE>6A</CODE_STRUCTURE><TYPE_STRUCTURE>D</TYPE_STRUCTURE></STRUCTURE><STRUCTURE><CODE_STRUCTURE>G1</CODE_STRUCTURE><TYPE_STRUCTURE>G</TYPE_STRUCTURE></STRUCTURE></STRUCTURES_ELEVE>
  </STRUCTURES>
 </DONNEES>
</BEE_ELEVES>"#;

    const RESPONSABLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<BEE_RESPONSABLES>
 <PARAMETRES><UAI>0123456A</UAI></PARAMETRES>
 <DONNEES>
  <PERSONNES>
   <PERSONNE PERSONNE_ID="P1"><NOM_USAGE>Martin</NOM_USAGE><PRENOM>Anne</PRENOM><MEL>Anne@Example.org</MEL><TEL_PORTABLE>0600000000</TEL_PORTABLE></PERSONNE>
   <PERSONNE PERSONNE_ID="P2"><NOM_USAGE>Martin</NOM_USAGE><PRENOM>Paul</PRENOM></PERSONNE>
   <PERSONNE PERSONNE_ID="P3"><NOM_USAGE>Autre</NOM_USAGE><PRENOM>Zoé</PRENOM></PERSONNE>
  </PERSONNES>
  <RESPONSABLES>
   <RESPONSABLE_ELEVE><ELEVE_ID>1</ELEVE_ID><PERSONNE_ID>P2</PERSONNE_ID><RESP_LEGAL>2</RESP_LEGAL><CODE_PARENTE>10</CODE_PARENTE></RESPONSABLE_ELEVE>
   <RESPONSABLE_ELEVE><ELEVE_ID>1</ELEVE_ID><PERSONNE_ID>P1</PERSONNE_ID><RESP_LEGAL>1</RESP_LEGAL><CODE_PARENTE>20</CODE_PARENTE></RESPONSABLE_ELEVE>
   <RESPONSABLE_ELEVE><ELEVE_ID>1</ELEVE_ID><PERSONNE_ID>P3</PERSONNE_ID><RESP_LEGAL>0</RESP_LEGAL><CODE_PARENTE>50</CODE_PARENTE></RESPONSABLE_ELEVE>
   <RESPONSABLE_ELEVE><ELEVE_ID>2</ELEVE_ID><PERSONNE_ID>PX</PERSONNE_ID><RESP_LEGAL>1</RESP_LEGAL></RESPONSABLE_ELEVE>
   <RESPONSABLE_ELEVE><ELEVE_ID>99</ELEVE_ID><PERSONNE_ID>P1</PERSONNE_ID><RESP_LEGAL>1</RESP_LEGAL></RESPONSABLE_ELEVE>
  </RESPONSABLES>
 </DONNEES>
</BEE_RESPONSABLES>"#;

    #[test]
    fn eleves_sans_responsables() {
        let l = lire(&FichiersSiecle {
            eleves: ELEVES,
            responsables: None,
        })
        .unwrap();
        assert_eq!(l.rapport.uai.as_deref(), Some("0123456A"));
        assert_eq!(l.rapport.annee, Some(2026));
        assert_eq!(l.rapport.nb_eleves_lus, 5);
        assert_eq!(l.rapport.nb_sortis_ignores, 1);
        assert_eq!(l.rapport.nb_doublons_ignores, 1);
        // Léa, Tom et la ligne incomplète (transmise pour être rejetée à l'aperçu).
        assert_eq!(l.eleves.len(), 3);
        let lea = &l.eleves[0];
        assert_eq!(lea.ine.as_deref(), Some("12345678901"));
        assert_eq!(
            lea.division.as_deref(),
            Some("6A"),
            "la division (D) prime sur le groupe (G)"
        );
        assert_eq!(lea.sexe.as_deref(), Some("F"));
        assert_eq!(l.rapport.nb_sans_ine, 1);
        assert!(l
            .rapport
            .avertissements
            .iter()
            .any(|a| a.code == "identite_incomplete"));
    }

    #[test]
    fn responsables_ordonnes_et_comptes() {
        let l = lire(&FichiersSiecle {
            eleves: ELEVES,
            responsables: Some(RESPONSABLES),
        })
        .unwrap();
        let lea = &l.eleves[0];
        assert_eq!(lea.responsables.len(), 2, "deux repris sur trois");
        assert_eq!(
            lea.responsables[0].prenom.as_deref(),
            Some("Anne"),
            "légal 1 en premier"
        );
        assert_eq!(lea.responsables[0].lien, "mere");
        assert_eq!(
            lea.responsables[0].email.as_deref(),
            Some("anne@example.org")
        );
        assert_eq!(lea.responsables[1].lien, "pere");
        assert_eq!(l.rapport.nb_responsables_en_trop, 1);
        assert_eq!(l.rapport.nb_liens_orphelins, 1);
        assert_eq!((l.rapport.nb_mere, l.rapport.nb_pere), (1, 1));
        assert!(l
            .rapport
            .avertissements
            .iter()
            .any(|a| a.code == "responsables_sans_eleve_importe"));
    }

    /// PA-10 : seules les valeurs 1 et 2 ouvrent des droits.
    #[test]
    fn responsable_legal_non_legal_absent_ou_inconnu() {
        let xml = |legal: &str| {
            format!(
                r#"<BEE_RESPONSABLES><PARAMETRES><UAI>0123456A</UAI></PARAMETRES><DONNEES><PERSONNES>
                <PERSONNE PERSONNE_ID="P1"><NOM_USAGE>Martin</NOM_USAGE><PRENOM>Anne</PRENOM></PERSONNE>
                </PERSONNES><RESPONSABLES><RESPONSABLE_ELEVE><ELEVE_ID>1</ELEVE_ID><PERSONNE_ID>P1</PERSONNE_ID>{legal}</RESPONSABLE_ELEVE></RESPONSABLES></DONNEES></BEE_RESPONSABLES>"#
            )
        };
        for (balise, legal, a_verifier) in [
            ("<RESP_LEGAL>1</RESP_LEGAL>", true, false),
            ("<RESP_LEGAL>2</RESP_LEGAL>", true, false),
            ("<RESP_LEGAL>0</RESP_LEGAL>", false, false),
            ("", false, true),
            ("<RESP_LEGAL></RESP_LEGAL>", false, true),
            ("<RESP_LEGAL>3</RESP_LEGAL>", false, true),
            ("<RESP_LEGAL>O</RESP_LEGAL>", false, true),
        ] {
            let responsables = xml(balise);
            let l = lire(&FichiersSiecle {
                eleves: ELEVES,
                responsables: Some(&responsables),
            })
            .unwrap();
            let r = &l.eleves[0].responsables[0];
            assert_eq!(
                (r.legal, r.legal_a_verifier),
                (legal, a_verifier),
                "{balise}"
            );
            assert_eq!(l.rapport.nb_non_legaux, usize::from(!legal), "{balise}");
            assert_eq!(
                l.rapport.nb_legal_a_verifier,
                usize::from(a_verifier),
                "{balise}"
            );
            assert_eq!(
                l.rapport
                    .avertissements
                    .iter()
                    .any(|a| a.code == "responsable_legal_a_verifier"),
                a_verifier,
                "{balise}"
            );
            let csv = vers_csv_scolia(&l.eleves);
            let ligne = csv.lines().nth(1).unwrap();
            let attendu = if legal { ";oui;" } else { ";non;" };
            assert!(ligne.ends_with(attendu), "{balise} : {ligne}");
        }
    }

    /// Le même responsable cité deux fois avec des valeurs contraires : au moindre droit.
    #[test]
    fn responsable_contradictoire_au_moindre_droit() {
        let responsables = r#"<BEE_RESPONSABLES><PARAMETRES><UAI>0123456A</UAI></PARAMETRES><DONNEES><PERSONNES>
          <PERSONNE PERSONNE_ID="P1"><NOM_USAGE>Martin</NOM_USAGE></PERSONNE></PERSONNES><RESPONSABLES>
          <RESPONSABLE_ELEVE><ELEVE_ID>1</ELEVE_ID><PERSONNE_ID>P1</PERSONNE_ID><RESP_LEGAL>1</RESP_LEGAL></RESPONSABLE_ELEVE>
          <RESPONSABLE_ELEVE><ELEVE_ID>1</ELEVE_ID><PERSONNE_ID>P1</PERSONNE_ID><RESP_LEGAL>0</RESP_LEGAL></RESPONSABLE_ELEVE>
          </RESPONSABLES></DONNEES></BEE_RESPONSABLES>"#;
        let l = lire(&FichiersSiecle {
            eleves: ELEVES,
            responsables: Some(responsables),
        })
        .unwrap();
        assert_eq!(l.eleves[0].responsables.len(), 1);
        let r = &l.eleves[0].responsables[0];
        assert_eq!((r.legal, r.legal_a_verifier), (false, true));
    }

    #[test]
    fn csv_echappe_et_en_tete_connu() {
        let l = lire(&FichiersSiecle {
            eleves: ELEVES,
            responsables: Some(RESPONSABLES),
        })
        .unwrap();
        let csv = vers_csv_scolia(&l.eleves);
        let mut lignes = csv.lines();
        assert_eq!(lignes.next().unwrap(), COLONNES_CSV.join(";"));
        assert!(csv.contains("\"Durand; fils\";Tom;05/06/2013;M"));
        assert_eq!(lignes.next().unwrap().split(';').count(), 19);
    }

    #[test]
    fn dtd_refusee_et_xml_invalide() {
        let piege = r#"<?xml version="1.0"?><!DOCTYPE x [<!ENTITY a "bb">]><ELEVES><ELEVE ELEVE_ID="1"/></ELEVES>"#;
        assert!(matches!(
            lire(&FichiersSiecle {
                eleves: piege,
                responsables: None
            }),
            Err(ErreurSiecle::XmlInvalide(_))
        ));
        assert!(matches!(
            lire(&FichiersSiecle {
                eleves: "<a><b></a>",
                responsables: None
            }),
            Err(ErreurSiecle::XmlInvalide(_))
        ));
        assert!(matches!(
            lire(&FichiersSiecle {
                eleves: "<a/>",
                responsables: None
            }),
            Err(ErreurSiecle::FichierInattendu(_))
        ));
    }

    #[test]
    fn responsables_d_un_autre_etablissement_refuses() {
        let autre = RESPONSABLES.replace("0123456A", "0999999Z");
        assert!(matches!(
            lire(&FichiersSiecle {
                eleves: ELEVES,
                responsables: Some(&autre)
            }),
            Err(ErreurSiecle::FichierInattendu(_))
        ));
    }

    #[test]
    fn numen_et_adresses_jamais_repris() {
        let x = r#"<R><ELEVES><ELEVE ELEVE_ID="1"><NOM_DE_FAMILLE>A</NOM_DE_FAMILLE><PRENOM>B</PRENOM><DATE_NAISS>01/01/2014</DATE_NAISS><NUMEN>SECRET</NUMEN><ADRESSE>rue X</ADRESSE></ELEVE></ELEVES></R>"#;
        let l = lire(&FichiersSiecle {
            eleves: x,
            responsables: None,
        })
        .unwrap();
        let csv = vers_csv_scolia(&l.eleves);
        assert!(!csv.contains("SECRET") && !csv.contains("rue X"));
    }

    #[test]
    fn decodage_latin1_et_utf8() {
        let latin1 = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a>\xE9t\xE9</a>";
        assert!(decoder_xml(latin1).unwrap().contains("été"));
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice("<a>é</a>".as_bytes());
        assert!(decoder_xml(&bom).unwrap().contains('é'));
        assert!(matches!(
            decoder_xml(b"<?xml version=\"1.0\" encoding=\"UTF-16\"?><a/>"),
            Err(ErreurSiecle::Encodage(_))
        ));
        assert!(decoder_xml(b"<a>\xFF</a>").is_err());
    }

    #[test]
    fn garde_fou_uai() {
        let sites = vec!["0123456A".to_string()];
        assert_eq!(controler_uai(Some("0123456a"), &sites), Ok(true));
        assert_eq!(
            controler_uai(Some("0999999Z"), &sites),
            Err(RefusIdentite::UaiEtrangere)
        );
        assert_eq!(
            controler_uai(Some("12"), &sites),
            Err(RefusIdentite::UaiMalFormee)
        );
        assert_eq!(controler_uai(Some("0123456A"), &[]), Ok(false));
        assert_eq!(controler_uai(None, &sites), Ok(false));
    }

    #[test]
    fn avertissements_tronques_mais_comptes() {
        let mut r = RapportSiecle::default();
        for _ in 0..(AVERTISSEMENTS_MAX + 50) {
            r.avertir("x", "m".into(), None);
        }
        assert_eq!(r.nb_avertissements, AVERTISSEMENTS_MAX + 50);
        assert_eq!(r.avertissements.len(), AVERTISSEMENTS_MAX);
    }
}
