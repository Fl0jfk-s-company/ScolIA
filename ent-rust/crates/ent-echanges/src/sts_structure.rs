//! Lecteur de la structure d'un export STS-web `sts_emp` (FX-03, lot X6, part « structure ») —
//! **logique pure**.
//!
//! Lit les **divisions**, les **groupes**, les **matières** et les **services** (qui enseigne
//! quoi, à quelle division ou à quel groupe) d'un fichier `sts_emp_<UAI>_<année>.xml`, et
//! produit des données normalisées et un **rapport** lisible. Les agents eux-mêmes (fonctions,
//! contrats) relèvent du lecteur des personnels : ce module ne retient d'un individu que son
//! identifiant STS et son nom, pour désigner à l'écran un enseignant qu'on ne sait pas rattacher.
//!
//! **Statut `Experimental` (R-X6, D-14).** Le schéma exact n'a pas été vérifié sur des fichiers
//! réels. Le lecteur est tolérant sur la **forme** (champ en attribut ou en balise ; service
//! rangé sous sa division ou son groupe, ou sous l'individu) mais **ne devine pas le sens** : une
//! valeur non reconnue est signalée, jamais inventée. Les deux rangements de services sont une
//! hypothèse annoncée dans le rapport, avec la répartition obtenue.
//!
//! Sécurité : `roxmltree` refuse toute DTD (pas d'entité externe ni d'expansion) et le nombre de
//! nœuds est borné. Le **NUMEN** et la **date de naissance** ne sont jamais lus (testé) : seules
//! les balises nécessaires sont consultées. Aucun message du rapport ne contient de nom ou de
//! prénom ; seul l'identifiant STS opaque d'un enseignant est cité.

use std::collections::{BTreeMap, BTreeSet};

use roxmltree::{Document, Node, ParsingOptions};

pub use crate::siecle::{decoder_xml, ErreurSiecle as ErreurSts};

/// Nombre maximal de nœuds XML acceptés par fichier.
pub const NOEUDS_MAX: u32 = 2_000_000;
/// Nombre maximal d'avertissements détaillés conservés (le compte reste exact).
pub const AVERTISSEMENTS_MAX: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatiereSts {
    pub code: String,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DivisionSts {
    pub code: String,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupeSts {
    pub code: String,
    pub libelle: String,
    /// Divisions d'appartenance déclarées (codes présents dans le fichier uniquement).
    pub divisions: Vec<String>,
}

/// Cible d'un service : une division entière ou un groupe.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CibleSts {
    Division(String),
    Groupe(String),
}

impl CibleSts {
    pub fn code(&self) -> &str {
        match self {
            Self::Division(c) | Self::Groupe(c) => c,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSts {
    /// Identifiant STS de l'enseignant (opaque).
    pub enseignant_id: String,
    pub matiere: String,
    pub cible: CibleSts,
    /// Modalité de cours telle que dans le fichier (`CG`, `CI`…), non interprétée.
    pub modalite: Option<String>,
    /// Heures hebdomadaires en centièmes d'heure (3 h 30 → 350).
    pub heures_centiemes: Option<i32>,
}

/// Enseignant cité par au moins un service (nom d'usage et prénom, jamais d'autre donnée).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnseignantSts {
    pub id: String,
    pub nom: Option<String>,
    pub prenom: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvertissementSts {
    /// Code stable : `matiere_inconnue`, `cible_inconnue`, `service_sans_enseignant`…
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RapportSts {
    pub uai: Option<String>,
    /// Millésime de début de l'année scolaire du fichier (2026 pour 2026-2027).
    pub annee: Option<i32>,
    pub nb_divisions: usize,
    pub nb_groupes: usize,
    pub nb_matieres: usize,
    pub nb_services: usize,
    pub nb_enseignants: usize,
    pub nb_doublons_ignores: usize,
    pub nb_services_sans_enseignant: usize,
    pub nb_services_sans_cible: usize,
    pub nb_services_sans_matiere: usize,
    pub nb_matieres_inconnues: usize,
    pub nb_cibles_inconnues: usize,
    /// Services rangés sous leur division ou groupe / sous l'individu (hypothèse de forme).
    pub nb_services_par_structure: usize,
    pub nb_services_par_individu: usize,
    pub nb_avertissements: usize,
    pub avertissements: Vec<AvertissementSts>,
    pub notes: Vec<String>,
}

impl RapportSts {
    fn avertir(&mut self, code: &'static str, message: String) {
        self.nb_avertissements += 1;
        if self.avertissements.len() < AVERTISSEMENTS_MAX {
            self.avertissements.push(AvertissementSts { code, message });
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LectureSts {
    pub matieres: Vec<MatiereSts>,
    pub divisions: Vec<DivisionSts>,
    pub groupes: Vec<GroupeSts>,
    pub services: Vec<ServiceSts>,
    pub enseignants: Vec<EnseignantSts>,
    pub rapport: RapportSts,
}

fn nom_est(n: &Node, nom: &str) -> bool {
    n.is_element() && n.tag_name().name() == nom
}

/// Valeur d'un champ porté par un attribut **ou** une balise enfant (forme tolérée).
fn champ(n: &Node, noms: &[&str]) -> Option<String> {
    for nom in noms {
        let v = n
            .attribute(*nom)
            .map(str::to_string)
            .or_else(|| {
                n.children()
                    .find(|c| nom_est(c, nom))
                    .and_then(|c| c.text().map(str::to_string))
            })
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
        if v.is_some() {
            return v;
        }
    }
    None
}

fn a_pour_ancetre(n: &Node, noms: &[&str]) -> bool {
    n.ancestors()
        .skip(1)
        .any(|a| noms.iter().any(|nom| nom_est(&a, nom)))
}

fn millesime(libelle: &str) -> Option<i32> {
    let debut: String = libelle.chars().take_while(char::is_ascii_digit).collect();
    let a: i32 = debut.parse().ok()?;
    (1990..=2100).contains(&a).then_some(a)
}

/// `3`, `3.5`, `3,50` → centièmes d'heure ; refuse le négatif, le non numérique, plus de 60 h.
fn heures(brut: &str) -> Option<i32> {
    let v: f64 = brut.trim().replace(',', ".").parse().ok()?;
    if !v.is_finite() || !(0.0..=60.0).contains(&v) {
        return None;
    }
    Some((v * 100.0).round() as i32)
}

fn libelle_de(n: &Node, code: &str) -> String {
    champ(
        n,
        &[
            "LIBELLE_LONG",
            "LIBELLE_EDITION",
            "LIBELLE_COURT",
            "LIBELLE",
        ],
    )
    .unwrap_or_else(|| code.to_string())
}

/// Code de la cible référencée par un nœud `DIVISION` / `GROUPE` de service.
fn code_de(n: &Node) -> Option<String> {
    champ(n, &["CODE"])
}

fn analyser(contenu: &str) -> Result<Document<'_>, ErreurSts> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: NOEUDS_MAX,
    };
    // Borne la profondeur avant l'analyseur, qui est récursif.
    crate::xml_sur::verifier_forme(contenu)
        .map_err(|m| ErreurSts::XmlInvalide(format!("XML refusé : {m}")))?;
    Document::parse_with_options(contenu, options).map_err(|e| {
        ErreurSts::XmlInvalide(format!("XML illisible (ligne {}) : {}", e.pos().row, e))
    })
}

/// Lit la structure d'un export `sts_emp` déjà décodé en texte (voir [`decoder_xml`]).
pub fn lire(contenu: &str) -> Result<LectureSts, ErreurSts> {
    let doc = analyser(contenu)?;
    let mut rapport = RapportSts::default();
    rapport.notes.push(
        "Lecteur expérimental : le schéma de l'export STS-web n'a pas encore été confirmé sur \
         des fichiers réels de plusieurs établissements. Relisez l'aperçu avant de valider."
            .into(),
    );
    rapport.notes.push(
        "Le NUMEN, la date de naissance et toute autre donnée personnelle d'un agent ne sont pas \
         lus."
            .into(),
    );

    let racine = doc.root_element();
    if !(nom_est(&racine, "STS_EDT")
        || doc
            .descendants()
            .any(|n| nom_est(&n, "DIVISION") || nom_est(&n, "GROUPE") || nom_est(&n, "SERVICE")))
    {
        return Err(ErreurSts::FichierInattendu(
            "ce fichier n'est pas un export STS-web (aucune division, aucun groupe, aucun service)"
                .into(),
        ));
    }

    rapport.uai = doc
        .descendants()
        .filter(|n| nom_est(n, "UAJ") || nom_est(n, "UAI"))
        .find_map(|n| n.text().map(|t| t.trim().to_uppercase()))
        .filter(|t| !t.is_empty())
        .or_else(|| champ(&racine, &["UAJ", "UAI"]).map(|u| u.to_uppercase()));
    rapport.annee = doc
        .descendants()
        .find(|n| nom_est(n, "ANNEE_SCOLAIRE"))
        .and_then(|n| {
            n.text()
                .map(str::to_string)
                .or_else(|| n.attribute("ANNEE").map(str::to_string))
        })
        .or_else(|| champ(&racine, &["ANNEE_SCOLAIRE"]))
        .as_deref()
        .and_then(millesime);

    // --- Matières -------------------------------------------------------------------------
    let mut matieres: BTreeMap<String, String> = BTreeMap::new();
    for n in doc.descendants().filter(|n| nom_est(n, "MATIERE")) {
        let Some(code) = champ(&n, &["CODE"]) else {
            continue;
        };
        if matieres.contains_key(&code) {
            rapport.nb_doublons_ignores += 1;
            continue;
        }
        matieres.insert(code.clone(), libelle_de(&n, &code));
    }

    // --- Divisions (définitions : hors service et hors individu) --------------------------
    let mut divisions: BTreeMap<String, String> = BTreeMap::new();
    for n in doc.descendants().filter(|n| nom_est(n, "DIVISION")) {
        if a_pour_ancetre(&n, &["SERVICE", "INDIVIDU", "GROUPE"]) {
            continue;
        }
        let Some(code) = code_de(&n) else {
            rapport.avertir(
                "division_sans_code",
                "une division sans code est ignorée".into(),
            );
            continue;
        };
        if divisions.contains_key(&code) {
            rapport.nb_doublons_ignores += 1;
            continue;
        }
        divisions.insert(code.clone(), libelle_de(&n, &code));
    }

    // --- Groupes (définitions : hors service et hors individu) ----------------------------
    let mut groupes: BTreeMap<String, GroupeSts> = BTreeMap::new();
    for n in doc.descendants().filter(|n| nom_est(n, "GROUPE")) {
        if a_pour_ancetre(&n, &["SERVICE", "INDIVIDU"]) {
            continue;
        }
        let Some(code) = code_de(&n) else {
            rapport.avertir("groupe_sans_code", "un groupe sans code est ignoré".into());
            continue;
        };
        if groupes.contains_key(&code) {
            rapport.nb_doublons_ignores += 1;
            continue;
        }
        let mut rattaches = BTreeSet::new();
        for d in n
            .descendants()
            .filter(|d| nom_est(d, "DIVISION_APPARTENANCE") || nom_est(d, "DIVISION"))
        {
            if let Some(c) = code_de(&d) {
                if divisions.contains_key(&c) {
                    rattaches.insert(c);
                } else {
                    rapport.avertir(
                        "division_de_groupe_inconnue",
                        format!("le groupe {code} cite la division {c}, absente du fichier"),
                    );
                }
            }
        }
        groupes.insert(
            code.clone(),
            GroupeSts {
                libelle: libelle_de(&n, &code),
                code,
                divisions: rattaches.into_iter().collect(),
            },
        );
    }

    // --- Individus (identifiant et nom seulement) -----------------------------------------
    let mut individus: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
    for n in doc.descendants().filter(|n| nom_est(n, "INDIVIDU")) {
        if let Some(id) = champ(&n, &["ID"]) {
            // Lecture ciblée : ni NUMEN, ni date de naissance, ni autre balise.
            let nom = champ(&n, &["NOM_USAGE", "NOM"]);
            let prenom = champ(&n, &["PRENOM"]);
            individus.entry(id).or_insert((nom, prenom));
        }
    }

    // --- Services -------------------------------------------------------------------------
    let mut services: Vec<ServiceSts> = Vec::new();
    let mut vus: BTreeSet<(String, String, CibleSts)> = BTreeSet::new();
    let mut cites: BTreeSet<String> = BTreeSet::new();

    for s in doc.descendants().filter(|n| nom_est(n, "SERVICE")) {
        let matiere = champ(&s, &["CODE_MATIERE", "MATIERE"]);
        let modalite = champ(&s, &["CODE_MOD_COURS", "MOD_COURS"]);
        let h = champ(&s, &["NB_H_COURS", "NB_HEURES", "HEURES"]).and_then(|v| heures(&v));

        // Enseignants et cibles selon le rangement.
        let mut enseignants: Vec<String> = Vec::new();
        let mut cibles: Vec<CibleSts> = Vec::new();
        let individu = s.ancestors().skip(1).find(|a| nom_est(a, "INDIVIDU"));
        if let Some(i) = individu {
            if let Some(id) = champ(&i, &["ID"]) {
                enseignants.push(id);
            }
            for c in s.descendants().skip(1) {
                if nom_est(&c, "DIVISION") {
                    if let Some(code) = code_de(&c) {
                        cibles.push(CibleSts::Division(code));
                    }
                } else if nom_est(&c, "GROUPE") {
                    if let Some(code) = code_de(&c) {
                        cibles.push(CibleSts::Groupe(code));
                    }
                }
            }
            rapport.nb_services_par_individu += 1;
        } else {
            let porteur = s
                .ancestors()
                .skip(1)
                .find(|a| nom_est(a, "DIVISION") || nom_est(a, "GROUPE"));
            if let Some(p) = porteur {
                if let Some(code) = code_de(&p) {
                    cibles.push(if nom_est(&p, "DIVISION") {
                        CibleSts::Division(code)
                    } else {
                        CibleSts::Groupe(code)
                    });
                }
            }
            for e in s.descendants().filter(|d| nom_est(d, "ENSEIGNANT")) {
                if let Some(id) = champ(&e, &["ID", "ID_ENSEIGNANT"]) {
                    enseignants.push(id);
                }
            }
            if let Some(id) = champ(&s, &["ID_ENSEIGNANT"]) {
                enseignants.push(id);
            }
            rapport.nb_services_par_structure += 1;
        }

        if matiere.is_none() {
            rapport.nb_services_sans_matiere += 1;
            rapport.avertir(
                "service_sans_matiere",
                "un service sans code de matière est ignoré".into(),
            );
            continue;
        }
        let matiere = matiere.unwrap_or_default();
        if cibles.is_empty() {
            rapport.nb_services_sans_cible += 1;
            rapport.avertir(
                "service_sans_cible",
                format!("un service de la matière {matiere} n'est rattaché à aucune division ni groupe : ignoré"),
            );
            continue;
        }
        if enseignants.is_empty() {
            rapport.nb_services_sans_enseignant += 1;
            rapport.avertir(
                "service_sans_enseignant",
                format!("un service de la matière {matiere} n'a pas d'enseignant : ignoré"),
            );
            continue;
        }
        if !matieres.contains_key(&matiere) {
            rapport.nb_matieres_inconnues += 1;
            rapport.avertir(
                "matiere_inconnue",
                format!("la matière {matiere} n'est pas dans la nomenclature du fichier : son code sert de libellé"),
            );
        }
        for cible in &cibles {
            let connue = match cible {
                CibleSts::Division(c) => divisions.contains_key(c),
                CibleSts::Groupe(c) => groupes.contains_key(c),
            };
            if !connue {
                rapport.nb_cibles_inconnues += 1;
                rapport.avertir(
                    "cible_inconnue",
                    format!(
                        "le service de la matière {matiere} vise {} absente du fichier : ignoré",
                        cible.code()
                    ),
                );
                continue;
            }
            for e in &enseignants {
                if !vus.insert((e.clone(), matiere.clone(), cible.clone())) {
                    rapport.nb_doublons_ignores += 1;
                    continue;
                }
                cites.insert(e.clone());
                services.push(ServiceSts {
                    enseignant_id: e.clone(),
                    matiere: matiere.clone(),
                    cible: cible.clone(),
                    modalite: modalite.clone(),
                    heures_centiemes: h,
                });
            }
        }
    }

    rapport.nb_divisions = divisions.len();
    rapport.nb_groupes = groupes.len();
    rapport.nb_matieres = matieres.len();
    rapport.nb_services = services.len();
    rapport.nb_enseignants = cites.len();
    if rapport.nb_services_par_individu > 0 && rapport.nb_services_par_structure > 0 {
        rapport.notes.push(
            "Le fichier mélange des services rangés sous les divisions/groupes et sous les \
             individus : vérifiez l'aperçu."
                .into(),
        );
    }
    rapport.notes.push(format!(
        "Hypothèse de forme : {} service(s) lu(s) sous une division ou un groupe, {} sous un individu.",
        rapport.nb_services_par_structure, rapport.nb_services_par_individu
    ));

    let enseignants = cites
        .into_iter()
        .map(|id| {
            let (nom, prenom) = individus.get(&id).cloned().unwrap_or((None, None));
            EnseignantSts { id, nom, prenom }
        })
        .collect();
    Ok(LectureSts {
        matieres: matieres
            .into_iter()
            .map(|(code, libelle)| MatiereSts { code, libelle })
            .collect(),
        divisions: divisions
            .into_iter()
            .map(|(code, libelle)| DivisionSts { code, libelle })
            .collect(),
        groupes: groupes.into_values().collect(),
        services,
        enseignants,
        rapport,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Forme A : services rangés sous la division / le groupe.
    const FORME_A: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<STS_EDT xmlns="urn:test">
 <PARAMETRES><UAJ>0123456a</UAJ><ANNEE_SCOLAIRE>2026</ANNEE_SCOLAIRE></PARAMETRES>
 <DONNEES>
  <STRUCTURE>
   <DIVISIONS>
    <DIVISION CODE="6A"><LIBELLE_EDITION>6e A</LIBELLE_EDITION>
     <SERVICES>
      <SERVICE CODE_MATIERE="020100" CODE_MOD_COURS="CG" NB_H_COURS="4,5"><ENSEIGNANTS><ENSEIGNANT ID="11" TYPE="epp"/></ENSEIGNANTS></SERVICE>
      <SERVICE CODE_MATIERE="020100" CODE_MOD_COURS="CG" NB_H_COURS="4,5"><ENSEIGNANTS><ENSEIGNANT ID="11" TYPE="epp"/></ENSEIGNANTS></SERVICE>
      <SERVICE CODE_MATIERE="999999"><ENSEIGNANTS><ENSEIGNANT ID="12"/></ENSEIGNANTS></SERVICE>
      <SERVICE CODE_MATIERE="020100"></SERVICE>
     </SERVICES>
    </DIVISION>
    <DIVISION CODE="6B"><LIBELLE_EDITION>6e B</LIBELLE_EDITION></DIVISION>
   </DIVISIONS>
   <GROUPES>
    <GROUPE CODE="6A-LV2"><LIBELLE_LONG>Allemand 6A</LIBELLE_LONG>
     <DIVISIONS_APPARTENANCE><DIVISION_APPARTENANCE CODE="6A"/><DIVISION_APPARTENANCE CODE="6Z"/></DIVISIONS_APPARTENANCE>
     <SERVICES><SERVICE CODE_MATIERE="020100"><ENSEIGNANTS><ENSEIGNANT ID="12"/></ENSEIGNANTS></SERVICE></SERVICES>
    </GROUPE>
   </GROUPES>
  </STRUCTURE>
  <NOMENCLATURES><MATIERES>
   <MATIERE CODE="020100"><CODE_GESTION>MATHS</CODE_GESTION><LIBELLE_LONG>MATHEMATIQUES</LIBELLE_LONG></MATIERE>
  </MATIERES></NOMENCLATURES>
  <INDIVIDUS>
   <INDIVIDU ID="11" TYPE="epp"><NOM_USAGE>Dupont</NOM_USAGE><PRENOM>Jean</PRENOM><DATE_NAISSANCE>01/02/1970</DATE_NAISSANCE><NUMEN>1AB23CD45EF67</NUMEN></INDIVIDU>
   <INDIVIDU ID="12"><NOM_USAGE>Durand</NOM_USAGE><PRENOM>Éva</PRENOM></INDIVIDU>
  </INDIVIDUS>
 </DONNEES>
</STS_EDT>"#;

    /// Forme B : services rangés sous l'individu, avec ses divisions / groupes.
    const FORME_B: &str = r#"<STS_EDT>
 <PARAMETRES><UAJ>0123456A</UAJ><ANNEE_SCOLAIRE>2026-2027</ANNEE_SCOLAIRE></PARAMETRES>
 <DONNEES>
  <STRUCTURE>
   <DIVISIONS><DIVISION CODE="5A"/><DIVISION CODE="5B"/></DIVISIONS>
   <GROUPES><GROUPE CODE="G5"><LIBELLE_LONG>Option</LIBELLE_LONG></GROUPE></GROUPES>
  </STRUCTURE>
  <NOMENCLATURES><MATIERES><MATIERE CODE="070800"><LIBELLE_COURT>ANGLAIS</LIBELLE_COURT></MATIERE></MATIERES></NOMENCLATURES>
  <INDIVIDUS>
   <INDIVIDU ID="7"><NOM_USAGE>Martin</NOM_USAGE><PRENOM>Lou</PRENOM>
    <SERVICES>
     <SERVICE CODE_MATIERE="070800" CODE_MOD_COURS="CG" NB_H_COURS="3"><DIVISIONS><DIVISION CODE="5A"/><DIVISION CODE="5B"/></DIVISIONS><GROUPES><GROUPE CODE="G5"/></GROUPES></SERVICE>
     <SERVICE CODE_MATIERE="070800"><DIVISIONS><DIVISION CODE="ZZ"/></DIVISIONS></SERVICE>
     <SERVICE CODE_MATIERE="070800"/>
    </SERVICES>
   </INDIVIDU>
  </INDIVIDUS>
 </DONNEES>
</STS_EDT>"#;

    #[test]
    fn forme_a_services_sous_la_structure() {
        let l = lire(FORME_A).unwrap();
        assert_eq!(l.rapport.uai.as_deref(), Some("0123456A"));
        assert_eq!(l.rapport.annee, Some(2026));
        assert_eq!(l.divisions.len(), 2);
        assert_eq!(l.divisions[0].libelle, "6e A");
        assert_eq!(l.groupes.len(), 1);
        assert_eq!(l.groupes[0].divisions, vec!["6A".to_string()]);
        assert!(l
            .rapport
            .avertissements
            .iter()
            .any(|a| a.code == "division_de_groupe_inconnue"));
        assert_eq!(l.matieres[0].libelle, "MATHEMATIQUES");
        // Maths 6A (11), matière inconnue 6A (12), maths groupe (12) ; le doublon et le service
        // sans enseignant sont écartés.
        assert_eq!(l.services.len(), 3);
        assert_eq!(l.rapport.nb_doublons_ignores, 1);
        assert_eq!(l.rapport.nb_services_sans_enseignant, 1);
        assert_eq!(l.rapport.nb_matieres_inconnues, 1);
        let s = &l.services[0];
        assert_eq!(s.heures_centiemes, Some(450));
        assert_eq!(s.modalite.as_deref(), Some("CG"));
        assert_eq!(l.rapport.nb_enseignants, 2);
    }

    #[test]
    fn forme_b_services_sous_l_individu() {
        let l = lire(FORME_B).unwrap();
        assert_eq!(l.rapport.annee, Some(2026));
        // 5A, 5B et le groupe pour le premier service ; cible inconnue et service vide écartés.
        assert_eq!(l.services.len(), 3);
        assert_eq!(l.rapport.nb_cibles_inconnues, 1);
        assert_eq!(l.rapport.nb_services_sans_cible, 1);
        assert!(l
            .services
            .iter()
            .any(|s| s.cible == CibleSts::Groupe("G5".into())));
        assert_eq!(l.matieres[0].libelle, "ANGLAIS");
        assert_eq!(l.enseignants[0].nom.as_deref(), Some("Martin"));
    }

    #[test]
    fn numen_et_date_de_naissance_jamais_lus() {
        let l = lire(FORME_A).unwrap();
        let tout = format!("{:?}", (&l.enseignants, &l.rapport, &l.services));
        assert!(!tout.contains("1AB23CD45EF67"), "NUMEN");
        assert!(!tout.contains("1970"), "date de naissance");
        // Le rapport ne contient aucun nom d'agent.
        let rapport = format!("{:?}", l.rapport);
        assert!(!rapport.contains("Dupont") && !rapport.contains("Durand"));
    }

    #[test]
    fn dtd_refusee_et_fichier_etranger() {
        let bombe = "<?xml version=\"1.0\"?><!DOCTYPE a [<!ENTITY x \"y\">]><STS_EDT>&x;</STS_EDT>";
        assert!(matches!(lire(bombe), Err(ErreurSts::XmlInvalide(_))));
        assert!(matches!(
            lire("<BEE_ELEVES><ELEVE/></BEE_ELEVES>"),
            Err(ErreurSts::FichierInattendu(_))
        ));
        assert!(matches!(lire("pas du xml"), Err(ErreurSts::XmlInvalide(_))));
    }

    #[test]
    fn lecture_stable_et_idempotente() {
        assert_eq!(lire(FORME_A).unwrap(), lire(FORME_A).unwrap());
    }

    #[test]
    fn heures_tolerees() {
        assert_eq!(heures("3"), Some(300));
        assert_eq!(heures("1,5"), Some(150));
        assert_eq!(heures(" 2.25 "), Some(225));
        assert_eq!(heures("-1"), None);
        assert_eq!(heures("abc"), None);
        assert_eq!(heures("100"), None);
    }
}
