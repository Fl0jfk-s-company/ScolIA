//! Socle 9 / 10, lot X16 : logiciels d'emploi du temps (aSc Timetables, FET). **Logique pure**.
//!
//! Seuls les formats publics sont lus ; aucun code tiers n'est repris (FET est AGPL-3.0 : on lit
//! son format, rien d'autre). Statut **expérimental** : les formats sont à confirmer sur des
//! fichiers réels (jeux d'or d'un pilote). Ce qui n'est pas compris est **écarté et dit**, jamais
//! deviné.
//!
//! Formats lus :
//! - aSc Timetables, export XML (`<timetable>` : `periods`, `subjects`, `teachers`, `classrooms`,
//!   `classes`, `groups`, `lessons`, `cards`) ;
//! - FET, fichier `.fet` : seules les activités **placées** par une contrainte
//!   `ConstraintActivityPreferredStartingTime` à 100 % le sont (cas du fichier
//!   `…_data_and_timetable.fet`) ;
//! - FET, export CSV de l'emploi du temps (une ligne par activité et par heure).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use chrono::{NaiveTime, TimeDelta};
use roxmltree::{Document, Node};

use crate::xml_sur::verifier_forme;

/// Taille maximale d'un fichier lu, en octets (texte décodé).
pub const TAILLE_MAX: usize = 8 * 1024 * 1024;
/// Nombre maximal de séances hebdomadaires tirées d'un fichier.
pub const SEANCES_MAX: usize = 5_000;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ErreurEdt {
    #[error("fichier vide")]
    Vide,
    #[error("fichier trop volumineux (8 Mo au plus)")]
    TropGros,
    #[error("fichier XML illisible : {0}")]
    Xml(&'static str),
    #[error("ce fichier n'est pas {0}")]
    Format(&'static str),
    #[error("horaires illisibles : {0}")]
    Horaires(String),
    #[error("trop de séances dans le fichier")]
    TropDeSeances,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Semaine {
    #[default]
    Toutes,
    A,
    B,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfExterne {
    pub nom: String,
    /// Vide quand le fichier n'en donne pas (toujours le cas de FET).
    pub courriel: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SalleExterne {
    pub nom: String,
    pub capacite: Option<u32>,
}

/// Une séance hebdomadaire placée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeanceExterne {
    pub classes: Vec<String>,
    /// Groupe qui n'est pas la classe entière (aSc).
    pub sous_groupe: Option<String>,
    pub matiere: String,
    pub profs: Vec<String>,
    /// 1 = lundi … 7 = dimanche.
    pub jour: u8,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub salle: Option<String>,
    pub semaine: Semaine,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjetEdt {
    pub classes: Vec<String>,
    pub profs: Vec<ProfExterne>,
    pub matieres: Vec<String>,
    pub salles: Vec<SalleExterne>,
    pub seances: Vec<SeanceExterne>,
    /// Ce qui n'a pas été repris, en clair.
    pub ignores: Vec<String>,
}

// ---------------------------------------------------------------------------------------
// Outils communs
// ---------------------------------------------------------------------------------------

fn controler_taille(texte: &str) -> Result<(), ErreurEdt> {
    if texte.trim().is_empty() {
        return Err(ErreurEdt::Vide);
    }
    if texte.len() > TAILLE_MAX {
        return Err(ErreurEdt::TropGros);
    }
    Ok(())
}

fn document(xml: &str) -> Result<Document<'_>, ErreurEdt> {
    let xml = xml.trim_start_matches('\u{feff}');
    verifier_forme(xml).map_err(ErreurEdt::Xml)?;
    Document::parse(xml).map_err(|_| ErreurEdt::Xml("document mal formé"))
}

/// `8:00`, `08:00`, `8h00`, `8h`, `08.00`.
pub fn lire_heure(s: &str) -> Option<NaiveTime> {
    let t = s.trim().to_ascii_lowercase().replace(['h', '.'], ":");
    let (h, m) = t.split_once(':')?;
    let m = m.trim();
    let m = if m.is_empty() { "0" } else { m };
    if h.len() > 2 || m.len() > 2 {
        return None;
    }
    NaiveTime::from_hms_opt(h.trim().parse().ok()?, m.parse().ok()?, 0)
}

/// Libellé d'heure FET : un début (`08:00`) ou une plage (`08:00-09:00`, `8h à 9h`).
fn lire_plage(s: &str) -> Option<(NaiveTime, Option<NaiveTime>)> {
    let t = s.replace(['–', '—'], "-").replace(" à ", "-");
    match t.split_once('-') {
        Some((a, b)) => {
            let (a, b) = (lire_heure(a)?, lire_heure(b)?);
            (b > a).then_some((a, Some(b)))
        }
        None => Some((lire_heure(&t)?, None)),
    }
}

fn lire_jour(s: &str) -> Option<u8> {
    let t: String = s.trim().to_lowercase().chars().take(3).collect();
    Some(match t.as_str() {
        "lun" | "mon" => 1,
        "mar" | "tue" => 2,
        "mer" | "wed" => 3,
        "jeu" | "thu" => 4,
        "ven" | "fri" => 5,
        "sam" | "sat" => 6,
        "dim" | "sun" => 7,
        _ => return None,
    })
}

fn pousser(projet: &mut ProjetEdt, s: SeanceExterne) -> Result<(), ErreurEdt> {
    if projet.seances.len() >= SEANCES_MAX {
        return Err(ErreurEdt::TropDeSeances);
    }
    projet.seances.push(s);
    Ok(())
}

fn ignorer(ignores: &mut Vec<String>, message: String) {
    if !ignores.contains(&message) {
        ignores.push(message);
    }
}

// ---------------------------------------------------------------------------------------
// aSc Timetables
// ---------------------------------------------------------------------------------------

fn elements<'a, 'i>(racine: Node<'a, 'i>, nom: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    racine
        .descendants()
        .filter(move |n| n.is_element() && n.tag_name().name() == nom)
}

fn attr<'a>(n: Node<'a, '_>, nom: &str) -> &'a str {
    n.attribute(nom).unwrap_or("").trim()
}

fn refs<'a>(n: Node<'a, '_>, nom: &str) -> Vec<&'a str> {
    attr(n, nom)
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

/// `id` → nom (ou abréviation si le nom manque).
fn noms_par_id<'a>(racine: Node<'a, '_>, balise: &'static str) -> HashMap<&'a str, String> {
    elements(racine, balise)
        .filter_map(|n| {
            let nom = match attr(n, "name") {
                "" => attr(n, "short"),
                v => v,
            };
            (!attr(n, "id").is_empty() && !nom.is_empty()).then(|| (attr(n, "id"), nom.to_string()))
        })
        .collect()
}

struct LeconAsc<'a> {
    matiere: String,
    classes: Vec<String>,
    sous_groupe: Option<String>,
    profs: Vec<String>,
    salles: Vec<&'a str>,
    duree: u32,
    toute_l_annee: bool,
}

/// Lit un export XML aSc Timetables.
pub fn lire_asc(xml: &str) -> Result<ProjetEdt, ErreurEdt> {
    controler_taille(xml)?;
    let doc = document(xml)?;
    let racine = doc.root_element();
    if racine.tag_name().name() != "timetable" {
        return Err(ErreurEdt::Format("un export XML aSc Timetables"));
    }

    let mut periodes: BTreeMap<u32, (NaiveTime, NaiveTime)> = BTreeMap::new();
    for p in elements(racine, "period") {
        let numero = attr(p, "period").parse::<u32>();
        let debut = lire_heure(attr(p, "starttime"));
        let fin = lire_heure(attr(p, "endtime"));
        match (numero, debut, fin) {
            (Ok(n), Some(d), Some(f)) if f > d => {
                periodes.insert(n, (d, f));
            }
            _ => return Err(ErreurEdt::Horaires("période sans heure de début ou de fin".into())),
        }
    }
    if periodes.is_empty() {
        return Err(ErreurEdt::Horaires("le fichier ne décrit aucune période".into()));
    }

    let matieres = noms_par_id(racine, "subject");
    let classes = noms_par_id(racine, "class");
    let profs = noms_par_id(racine, "teacher");
    let salles = noms_par_id(racine, "classroom");

    let mut projet = ProjetEdt::default();
    for n in elements(racine, "class") {
        if let Some(nom) = classes.get(attr(n, "id")) {
            projet.classes.push(nom.clone());
        }
    }
    for n in elements(racine, "subject") {
        if let Some(nom) = matieres.get(attr(n, "id")) {
            projet.matieres.push(nom.clone());
        }
    }
    for n in elements(racine, "teacher") {
        if let Some(nom) = profs.get(attr(n, "id")) {
            projet.profs.push(ProfExterne {
                nom: nom.clone(),
                courriel: attr(n, "email").to_string(),
            });
        }
    }
    for n in elements(racine, "classroom") {
        if let Some(nom) = salles.get(attr(n, "id")) {
            projet.salles.push(SalleExterne {
                nom: nom.clone(),
                capacite: attr(n, "capacity").parse().ok(),
            });
        }
    }

    // id de groupe → (nom, classe entière).
    let groupes: HashMap<&str, (&str, bool)> = elements(racine, "group")
        .map(|g| (attr(g, "id"), (attr(g, "name"), attr(g, "entireclass") == "1")))
        .collect();

    let termes_par_id: HashMap<&str, &str> = elements(racine, "termsdef").map(|t| (attr(t, "id"), attr(t, "terms"))).collect();
    // Une référence inconnue reste visible (« ? ») : la leçon est écartée, jamais prise pour un cours à une seule classe.
    let mut lecons: HashMap<&str, LeconAsc> = HashMap::new();
    for l in elements(racine, "lesson") {
        let id = attr(l, "id");
        if id.is_empty() {
            continue;
        }
        let sous_groupes: Vec<&str> = refs(l, "groupids")
            .iter()
            .filter_map(|g| groupes.get(g))
            .filter(|(_, entiere)| !entiere)
            .map(|(nom, _)| *nom)
            .collect();
        let termes = termes_par_id.get(attr(l, "termsdefid")).copied().unwrap_or("");
        lecons.insert(
            id,
            LeconAsc {
                matiere: matieres.get(attr(l, "subjectid")).cloned().unwrap_or_default(),
                classes: refs(l, "classids")
                    .iter()
                    .map(|c| classes.get(c).cloned().unwrap_or_else(|| "?".into()))
                    .collect(),
                sous_groupe: (!sous_groupes.is_empty()).then(|| sous_groupes.join(", ")),
                profs: refs(l, "teacherids")
                    .iter()
                    .map(|t| profs.get(t).cloned().unwrap_or_else(|| "?".into()))
                    .collect(),
                salles: refs(l, "classroomids"),
                duree: attr(l, "periodspercard").parse().unwrap_or(1).clamp(1, 24),
                // `terms="1"` ou tout à « 1 » (ou plusieurs définitions « au choix », avec virgules).
                toute_l_annee: termes.is_empty() || termes.contains(',') || !termes.contains('0'),
            },
        );
    }

    // (leçon, jours, semaines, salles) → périodes des cartes.
    let mut cartes: BTreeMap<(&str, &str, &str, &str), BTreeSet<u32>> = BTreeMap::new();
    for c in elements(racine, "card") {
        let Ok(periode) = attr(c, "period").parse::<u32>() else {
            ignorer(&mut projet.ignores, "carte sans période : ignorée".into());
            continue;
        };
        cartes
            .entry((
                attr(c, "lessonid"),
                attr(c, "days"),
                attr(c, "weeks"),
                attr(c, "classroomids"),
            ))
            .or_default()
            .insert(periode);
    }

    for ((lecon, jours, semaines, salles_carte), periodes_carte) in cartes {
        let Some(l) = lecons.get(lecon) else {
            ignorer(&mut projet.ignores, "carte d'un cours inconnu : ignorée".into());
            continue;
        };
        let nom = format!("{} ({})", l.matiere, l.classes.join(", "));
        if !l.toute_l_annee {
            ignorer(
                &mut projet.ignores,
                format!("{nom} : cours limité à une partie de l'année"),
            );
            continue;
        }
        let semaine = match semaines {
            "" | "1" | "11" => Semaine::Toutes,
            "10" => Semaine::A,
            "01" => Semaine::B,
            _ => {
                ignorer(
                    &mut projet.ignores,
                    format!("{nom} : rythme de semaines « {semaines} » non pris en charge"),
                );
                continue;
            }
        };
        let choix: Vec<&str> = salles_carte
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        // Sans salle sur la carte, la leçon ne vaut que si elle n'en propose qu'une.
        let salle = match (choix.first(), l.salles.as_slice()) {
            (Some(s), _) => salles.get(s).cloned(),
            (None, [seule]) => salles.get(seule).cloned(),
            _ => None,
        };
        let jours: Vec<u8> = jours
            .chars()
            .take(7)
            .zip(1u8..)
            .filter_map(|(c, j)| (c == '1').then_some(j))
            .collect();
        if jours.is_empty() {
            ignorer(&mut projet.ignores, format!("{nom} : carte sans jour"));
            continue;
        }
        // Une carte par période de début, ou une par période occupée : les deux sont admises.
        let mut couvert_jusqu_a = 0u32;
        for p in periodes_carte {
            if p < couvert_jusqu_a {
                continue;
            }
            couvert_jusqu_a = p.saturating_add(l.duree);
            let (Some((debut, _)), Some((_, fin))) = (
                periodes.get(&p),
                periodes.get(&p.saturating_add(l.duree - 1)),
            ) else {
                ignorer(&mut projet.ignores, format!("{nom} : période inconnue"));
                continue;
            };
            for &jour in &jours {
                pousser(
                    &mut projet,
                    SeanceExterne {
                        classes: l.classes.clone(),
                        sous_groupe: l.sous_groupe.clone(),
                        matiere: l.matiere.clone(),
                        profs: l.profs.clone(),
                        jour,
                        debut: *debut,
                        fin: *fin,
                        salle: salle.clone(),
                        semaine,
                    },
                )?;
            }
        }
    }
    Ok(projet)
}

// ---------------------------------------------------------------------------------------
// FET
// ---------------------------------------------------------------------------------------

fn enfant<'a, 'i>(n: Node<'a, 'i>, nom: &str) -> Option<Node<'a, 'i>> {
    n.children()
        .find(|c| c.is_element() && c.tag_name().name() == nom)
}

fn texte<'a>(n: Node<'a, '_>, nom: &str) -> &'a str {
    enfant(n, nom).and_then(|c| c.text()).unwrap_or("").trim()
}

fn textes(n: Node<'_, '_>, nom: &str) -> Vec<String> {
    n.children()
        .filter(|c| c.is_element() && c.tag_name().name() == nom)
        .filter_map(|c| c.text())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

fn liste<'a, 'i>(racine: Node<'a, 'i>, liste: &str, element: &'static str) -> Vec<Node<'a, 'i>> {
    enfant(racine, liste)
        .map(|l| {
            l.children()
                .filter(|c| c.is_element() && c.tag_name().name() == element)
                .collect()
        })
        .unwrap_or_default()
}

/// Heures FET → (début, fin) : la fin est celle de la plage, sinon le début de l'heure suivante,
/// sinon (dernière heure) la même durée que la précédente.
fn horaires_fet(libelles: &[&str]) -> Result<Vec<(NaiveTime, NaiveTime)>, ErreurEdt> {
    let lus: Vec<(NaiveTime, Option<NaiveTime>)> = libelles
        .iter()
        .map(|l| {
            lire_plage(l).ok_or_else(|| {
                ErreurEdt::Horaires(format!(
                    "« {l} » n'est pas une heure (nommez les heures « 08:00 » ou « 08:00-09:00 »)"
                ))
            })
        })
        .collect::<Result<_, _>>()?;
    let mut sortie: Vec<(NaiveTime, NaiveTime)> = Vec::with_capacity(lus.len());
    for (i, (debut, fin)) in lus.iter().enumerate() {
        let fin = fin
            .or_else(|| lus.get(i + 1).map(|s| s.0))
            .or_else(|| {
                sortie
                    .last()
                    .map(|(d, f)| debut.overflowing_add_signed(*f - *d).0)
            })
            .filter(|f| f > debut)
            .ok_or_else(|| ErreurEdt::Horaires("durée des heures impossible à déduire".into()))?;
        sortie.push((*debut, fin));
    }
    Ok(sortie)
}

/// Lit un fichier `.fet`. Les activités sans placement imposé sont écartées et comptées.
pub fn lire_fet(xml: &str) -> Result<ProjetEdt, ErreurEdt> {
    controler_taille(xml)?;
    let doc = document(xml)?;
    let racine = doc.root_element();
    if racine.tag_name().name() != "fet" {
        return Err(ErreurEdt::Format("un fichier FET (.fet)"));
    }
    let noms = |l: &str, e: &'static str| -> Vec<String> {
        liste(racine, l, e)
            .into_iter()
            .map(|n| texte(n, "Name").to_string())
            .filter(|n| !n.is_empty())
            .collect()
    };
    let jours = noms("Days_List", "Day");
    let libelles = noms("Hours_List", "Hour");
    if jours.is_empty() || libelles.is_empty() {
        return Err(ErreurEdt::Horaires("jours ou heures absents".into()));
    }
    let libelles_ref: Vec<&str> = libelles.iter().map(String::as_str).collect();
    let horaires = horaires_fet(&libelles_ref)?;

    let mut projet = ProjetEdt {
        matieres: noms("Subjects_List", "Subject"),
        profs: noms("Teachers_List", "Teacher")
            .into_iter()
            .map(|nom| ProfExterne {
                nom,
                courriel: String::new(),
            })
            .collect(),
        salles: liste(racine, "Rooms_List", "Room")
            .into_iter()
            .map(|r| SalleExterne {
                nom: texte(r, "Name").to_string(),
                capacite: texte(r, "Capacity").parse().ok(),
            })
            .collect(),
        ..Default::default()
    };

    let actives = |c: &Node| {
        texte(*c, "Active") != "false"
            && texte(*c, "Weight_Percentage")
                .parse::<f64>()
                .is_ok_and(|p| p >= 100.0)
    };
    let mut debuts: HashMap<&str, (&str, &str)> = HashMap::new();
    for c in liste(
        racine,
        "Time_Constraints_List",
        "ConstraintActivityPreferredStartingTime",
    ) {
        let (id, jour, heure) = (
            texte(c, "Activity_Id"),
            texte(c, "Preferred_Day"),
            texte(c, "Preferred_Hour"),
        );
        if actives(&c) && !jour.is_empty() && !heure.is_empty() {
            debuts.entry(id).or_insert((jour, heure));
        }
    }
    let mut salles: HashMap<&str, &str> = HashMap::new();
    for c in liste(
        racine,
        "Space_Constraints_List",
        "ConstraintActivityPreferredRoom",
    ) {
        if actives(&c) {
            salles
                .entry(texte(c, "Activity_Id"))
                .or_insert(texte(c, "Room"));
        }
    }

    let mut classes: BTreeSet<String> = BTreeSet::new();
    let mut non_placees = 0usize;
    for a in liste(racine, "Activities_List", "Activity") {
        if texte(a, "Active") == "false" {
            continue;
        }
        let id = texte(a, "Id");
        let matiere = texte(a, "Subject").to_string();
        let publics = textes(a, "Students");
        let Some((jour, heure)) = debuts.get(id) else {
            non_placees += 1;
            continue;
        };
        let jour = lire_jour(jour).or_else(|| {
            jours
                .iter()
                .position(|j| j == jour)
                .and_then(|i| u8::try_from(i + 1).ok())
                .filter(|j| *j <= 7)
        });
        let rang = libelles.iter().position(|h| h == heure);
        let duree = texte(a, "Duration").parse::<usize>().unwrap_or(1).clamp(1, 24);
        let (Some(jour), Some(debut), Some(fin)) = (
            jour,
            rang.and_then(|r| horaires.get(r)),
            rang.and_then(|r| horaires.get(r + duree - 1)),
        ) else {
            ignorer(
                &mut projet.ignores,
                format!("activité {id} ({matiere}) : jour ou heure inconnus"),
            );
            continue;
        };
        classes.extend(publics.iter().cloned());
        let salle = salles.get(id).filter(|s| !s.is_empty()).map(|s| s.to_string());
        pousser(
            &mut projet,
            SeanceExterne {
                classes: publics,
                sous_groupe: None,
                matiere,
                profs: textes(a, "Teacher"),
                jour,
                debut: debut.0,
                fin: fin.1,
                salle,
                semaine: Semaine::Toutes,
            },
        )?;
    }
    projet.classes = classes.into_iter().collect();
    if non_placees > 0 {
        ignorer(
            &mut projet.ignores,
            format!(
                "{non_placees} activité(s) non placée(s) dans ce fichier (déposez le fichier « data_and_timetable » produit par FET après la génération)"
            ),
        );
    }
    Ok(projet)
}

/// CSV à virgules, guillemets doublés, retours à la ligne admis entre guillemets.
fn lignes_csv(texte: &str) -> Vec<Vec<String>> {
    let mut lignes = Vec::new();
    let mut ligne = Vec::new();
    let mut champ = String::new();
    let mut entre_guillemets = false;
    let mut c = texte.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(x) = c.next() {
        match x {
            '"' if entre_guillemets && c.peek() == Some(&'"') => {
                champ.push('"');
                c.next();
            }
            '"' => entre_guillemets = !entre_guillemets,
            ',' if !entre_guillemets => ligne.push(std::mem::take(&mut champ)),
            '\n' if !entre_guillemets => {
                ligne.push(std::mem::take(&mut champ));
                lignes.push(std::mem::take(&mut ligne));
            }
            '\r' if !entre_guillemets => {}
            _ => champ.push(x),
        }
    }
    if !champ.is_empty() || !ligne.is_empty() {
        ligne.push(champ);
        lignes.push(ligne);
    }
    lignes.retain(|l| l.iter().any(|v| !v.trim().is_empty()));
    lignes
}

/// Lit l'export CSV de l'emploi du temps de FET (une ligne par activité et par heure).
pub fn lire_fet_csv(csv: &str) -> Result<ProjetEdt, ErreurEdt> {
    controler_taille(csv)?;
    let lignes = lignes_csv(csv);
    let Some(titres) = lignes.first() else {
        return Err(ErreurEdt::Vide);
    };
    let colonne = |nom: &str| titres.iter().position(|t| t.trim() == nom);
    let (Some(c_id), Some(c_jour), Some(c_heure), Some(c_pub), Some(c_mat), Some(c_prof)) = (
        colonne("Activity Id"),
        colonne("Day"),
        colonne("Hour"),
        colonne("Students Sets"),
        colonne("Subject"),
        colonne("Teachers"),
    ) else {
        return Err(ErreurEdt::Format("un export CSV d'emploi du temps FET"));
    };
    let c_salle = colonne("Room");
    let val = |l: &[String], i: usize| l.get(i).map(|v| v.trim().to_string()).unwrap_or_default();
    let morceaux = |v: String| -> Vec<String> {
        v.split('+')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    };

    // Durée d'une heure sans plage : le plus petit écart entre deux débuts présents.
    let mut debuts = BTreeSet::new();
    for l in &lignes[1..] {
        let h = val(l, c_heure);
        let Some((debut, _)) = lire_plage(&h) else {
            return Err(ErreurEdt::Horaires(format!("« {h} » n'est pas une heure")));
        };
        debuts.insert(debut);
    }
    let pas: Option<TimeDelta> = debuts
        .iter()
        .zip(debuts.iter().skip(1))
        .map(|(a, b)| *b - *a)
        .min();

    type Cle = (String, u8, String);
    let mut plages: BTreeMap<Cle, BTreeSet<(NaiveTime, NaiveTime)>> = BTreeMap::new();
    let mut details: HashMap<Cle, &Vec<String>> = HashMap::new();
    let mut projet = ProjetEdt::default();
    for l in &lignes[1..] {
        let Some(jour) = lire_jour(&val(l, c_jour)) else {
            return Err(ErreurEdt::Horaires(format!(
                "jour « {} » inconnu",
                val(l, c_jour)
            )));
        };
        let Some((debut, fin)) = lire_plage(&val(l, c_heure)) else {
            continue;
        };
        let Some(fin) = fin
            .or_else(|| pas.map(|p| debut.overflowing_add_signed(p).0))
            .filter(|f| *f > debut)
        else {
            return Err(ErreurEdt::Horaires(
                "durée des heures impossible à déduire (nommez les heures « 08:00-09:00 »)".into(),
            ));
        };
        let salle = c_salle.map(|i| val(l, i)).unwrap_or_default();
        let cle = (val(l, c_id), jour, salle);
        plages.entry(cle.clone()).or_default().insert((debut, fin));
        details.entry(cle).or_insert(l);
    }

    let mut classes = BTreeSet::new();
    let mut matieres = BTreeSet::new();
    let mut profs = BTreeSet::new();
    let mut salles = BTreeSet::new();
    for (cle, heures) in plages {
        let l = details[&cle];
        // Heures jointives d'une même activité : une seule séance.
        let mut blocs: Vec<(NaiveTime, NaiveTime)> = Vec::new();
        for (d, f) in heures {
            match blocs.last_mut() {
                Some(b) if b.1 == d => b.1 = f,
                _ => blocs.push((d, f)),
            }
        }
        let publics = morceaux(val(l, c_pub));
        let enseignants = morceaux(val(l, c_prof));
        let matiere = val(l, c_mat);
        classes.extend(publics.iter().cloned());
        profs.extend(enseignants.iter().cloned());
        matieres.insert(matiere.clone());
        let salle = (!cle.2.is_empty()).then(|| cle.2.clone());
        salles.extend(salle.clone());
        for (debut, fin) in blocs {
            pousser(
                &mut projet,
                SeanceExterne {
                    classes: publics.clone(),
                    sous_groupe: None,
                    matiere: matiere.clone(),
                    profs: enseignants.clone(),
                    jour: cle.1,
                    debut,
                    fin,
                    salle: salle.clone(),
                    semaine: Semaine::Toutes,
                },
            )?;
        }
    }
    projet.classes = classes.into_iter().collect();
    projet.matieres = matieres.into_iter().filter(|m| !m.is_empty()).collect();
    projet.profs = profs
        .into_iter()
        .map(|nom| ProfExterne {
            nom,
            courriel: String::new(),
        })
        .collect();
    projet.salles = salles
        .into_iter()
        .map(|nom| SalleExterne {
            nom,
            capacite: None,
        })
        .collect();
    Ok(projet)
}

// ---------------------------------------------------------------------------------------
// Écriture
// ---------------------------------------------------------------------------------------

/// Valeur XML échappée ; les caractères interdits en XML 1.0 sont retirés.
fn x(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c if c.is_control() => o.push(' '),
            '\u{fffe}' | '\u{ffff}' => {}
            c => o.push(c),
        }
    }
    o
}

/// Noms distincts et non vides, dans l'ordre reçu (FET et aSc désignent par le nom ou l'ordre).
fn uniques<'a>(noms: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut vus = HashSet::new();
    noms.into_iter()
        .filter(|n| !n.is_empty() && vus.insert(*n))
        .collect()
}

/// Rangs (début, fin inclus) d'une séance dans la grille, `None` si elle n'y tombe pas juste.
fn rangs(horaires: &[(NaiveTime, NaiveTime)], s: &SeanceExterne) -> Option<(usize, usize)> {
    let a = horaires.iter().position(|h| h.0 == s.debut)?;
    let b = horaires.iter().position(|h| h.1 == s.fin)?;
    (b >= a).then_some((a, b))
}

/// Écrit un XML aSc Timetables : structure, et cartes des séances qui tombent sur la grille.
pub fn ecrire_asc(p: &ProjetEdt, horaires: &[(NaiveTime, NaiveTime)]) -> String {
    let classes = uniques(p.classes.iter().map(String::as_str));
    let matieres = uniques(p.matieres.iter().map(String::as_str));
    let profs = uniques(p.profs.iter().map(|t| t.nom.as_str()));
    let salles = uniques(p.salles.iter().map(|s| s.nom.as_str()));
    let id = |prefixe: &str, liste: &[&str], nom: &str| {
        liste
            .iter()
            .position(|n| *n == nom)
            .map(|i| format!("{prefixe}{}", i + 1))
    };
    let mut o = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<timetable importtype=\"database\" options=\"idprefix:SCOLIA\">\n",
    );
    o.push_str("<periods options=\"canadd\" columns=\"period,name,short,starttime,endtime\">\n");
    for (i, (d, f)) in horaires.iter().enumerate() {
        let n = i + 1;
        let _ = writeln!(
            o,
            "<period period=\"{n}\" name=\"{n}\" short=\"{n}\" starttime=\"{}\" endtime=\"{}\"/>",
            d.format("%H:%M"),
            f.format("%H:%M")
        );
    }
    o.push_str("</periods>\n<subjects options=\"canadd\" columns=\"id,name,short\">\n");
    for (i, n) in matieres.iter().enumerate() {
        let _ = writeln!(o, "<subject id=\"M{}\" name=\"{n}\" short=\"{n}\"/>", i + 1, n = x(n));
    }
    o.push_str("</subjects>\n<teachers options=\"canadd\" columns=\"id,name,short,email\">\n");
    for (i, n) in profs.iter().enumerate() {
        let courriel = p
            .profs
            .iter()
            .find(|t| t.nom == *n)
            .map(|t| t.courriel.as_str())
            .unwrap_or("");
        let _ = writeln!(
            o,
            "<teacher id=\"P{}\" name=\"{n}\" short=\"{n}\" email=\"{}\"/>",
            i + 1,
            x(courriel),
            n = x(n)
        );
    }
    o.push_str("</teachers>\n<classrooms options=\"canadd\" columns=\"id,name,short,capacity\">\n");
    for (i, n) in salles.iter().enumerate() {
        let capacite = p
            .salles
            .iter()
            .find(|s| s.nom == *n)
            .and_then(|s| s.capacite)
            .map_or_else(|| "*".to_string(), |c| c.to_string());
        let _ = writeln!(
            o,
            "<classroom id=\"S{}\" name=\"{n}\" short=\"{n}\" capacity=\"{capacite}\"/>",
            i + 1,
            n = x(n)
        );
    }
    o.push_str("</classrooms>\n<classes options=\"canadd\" columns=\"id,name,short\">\n");
    for (i, n) in classes.iter().enumerate() {
        let _ = writeln!(o, "<class id=\"C{}\" name=\"{n}\" short=\"{n}\"/>", i + 1, n = x(n));
    }
    o.push_str("</classes>\n<groups options=\"canadd\" columns=\"id,name,classid,entireclass\">\n");
    for i in 1..=classes.len() {
        let _ = writeln!(
            o,
            "<group id=\"G{i}\" name=\"Classe entière\" classid=\"C{i}\" entireclass=\"1\"/>"
        );
    }
    o.push_str("</groups>\n");

    let mut lecons = String::new();
    let mut cartes = String::new();
    let mut n = 0;
    for s in &p.seances {
        let Some((a, b)) = rangs(horaires, s) else {
            continue;
        };
        n += 1;
        let classids: Vec<String> = s.classes.iter().filter_map(|c| id("C", &classes, c)).collect();
        let teacherids: Vec<String> = s.profs.iter().filter_map(|t| id("P", &profs, t)).collect();
        let salle = s
            .salle
            .as_deref()
            .and_then(|r| id("S", &salles, r))
            .unwrap_or_default();
        let _ = writeln!(
            lecons,
            "<lesson id=\"L{n}\" subjectid=\"{}\" classids=\"{}\" teacherids=\"{}\" classroomids=\"{salle}\" periodspercard=\"{}\" periodsperweek=\"{}\"/>",
            id("M", &matieres, &s.matiere).unwrap_or_default(),
            classids.join(","),
            teacherids.join(","),
            b - a + 1,
            b - a + 1,
        );
        let jours: String = (1..=7u8)
            .map(|j| if j == s.jour { '1' } else { '0' })
            .collect();
        let semaines = match s.semaine {
            Semaine::Toutes => "11",
            Semaine::A => "10",
            Semaine::B => "01",
        };
        let _ = writeln!(
            cartes,
            "<card lessonid=\"L{n}\" classroomids=\"{salle}\" period=\"{}\" weeks=\"{semaines}\" days=\"{jours}\"/>",
            a + 1
        );
    }
    let _ = write!(
        o,
        "<lessons options=\"canadd\">\n{lecons}</lessons>\n<cards options=\"canadd\">\n{cartes}</cards>\n</timetable>\n"
    );
    o
}

/// Écrit un fichier `.fet` : structure, activités et placements des séances sur la grille.
/// FET n'a pas de semaines A/B : seules les séances de toutes les semaines sont écrites.
pub fn ecrire_fet(p: &ProjetEdt, horaires: &[(NaiveTime, NaiveTime)]) -> String {
    const JOURS: [&str; 7] = [
        "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
    ];
    let libelles: Vec<String> = horaires
        .iter()
        .map(|(d, f)| format!("{}-{}", d.format("%H:%M"), f.format("%H:%M")))
        .collect();
    let seances: Vec<(&SeanceExterne, usize, usize)> = p
        .seances
        .iter()
        .filter(|s| s.semaine == Semaine::Toutes && (1..=7).contains(&s.jour))
        .filter_map(|s| rangs(horaires, s).map(|(a, b)| (s, a, b)))
        .collect();
    let nb_jours = seances.iter().map(|(s, ..)| s.jour).max().unwrap_or(5).max(5);

    let mut o = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<fet version=\"6.0.0\">\n<Institution_Name>ScolIA</Institution_Name>\n<Comments></Comments>\n",
    );
    let _ = writeln!(o, "<Days_List>\n<Number_of_Days>{nb_jours}</Number_of_Days>");
    for j in JOURS.iter().take(usize::from(nb_jours)) {
        let _ = writeln!(o, "<Day><Name>{j}</Name></Day>");
    }
    let _ = writeln!(
        o,
        "</Days_List>\n<Hours_List>\n<Number_of_Hours>{}</Number_of_Hours>",
        libelles.len()
    );
    for h in &libelles {
        let _ = writeln!(o, "<Hour><Name>{h}</Name></Hour>");
    }
    o.push_str("</Hours_List>\n<Subjects_List>\n");
    for n in uniques(p.matieres.iter().map(String::as_str)) {
        let _ = writeln!(o, "<Subject><Name>{}</Name></Subject>", x(n));
    }
    o.push_str("</Subjects_List>\n<Activity_Tags_List>\n</Activity_Tags_List>\n<Teachers_List>\n");
    for n in uniques(p.profs.iter().map(|t| t.nom.as_str())) {
        let _ = writeln!(o, "<Teacher><Name>{}</Name></Teacher>", x(n));
    }
    o.push_str("</Teachers_List>\n<Students_List>\n");
    for n in uniques(p.classes.iter().map(String::as_str)) {
        let _ = writeln!(
            o,
            "<Year><Name>{}</Name><Number_of_Students>0</Number_of_Students></Year>",
            x(n)
        );
    }
    o.push_str("</Students_List>\n<Activities_List>\n");
    for (i, (s, a, b)) in seances.iter().enumerate() {
        o.push_str("<Activity>");
        for t in &s.profs {
            let _ = write!(o, "<Teacher>{}</Teacher>", x(t));
        }
        let _ = write!(o, "<Subject>{}</Subject>", x(&s.matiere));
        for c in &s.classes {
            let _ = write!(o, "<Students>{}</Students>", x(c));
        }
        let duree = b - a + 1;
        let _ = writeln!(
            o,
            "<Duration>{duree}</Duration><Total_Duration>{duree}</Total_Duration><Id>{}</Id><Activity_Group_Id>0</Activity_Group_Id><Active>true</Active></Activity>",
            i + 1
        );
    }
    o.push_str("</Activities_List>\n<Buildings_List>\n</Buildings_List>\n<Rooms_List>\n");
    for n in uniques(p.salles.iter().map(|s| s.nom.as_str())) {
        let capacite = p
            .salles
            .iter()
            .find(|s| s.nom == n)
            .and_then(|s| s.capacite)
            .unwrap_or(30_000);
        let _ = writeln!(
            o,
            "<Room><Name>{}</Name><Building></Building><Capacity>{capacite}</Capacity></Room>",
            x(n)
        );
    }
    o.push_str("</Rooms_List>\n<Time_Constraints_List>\n<ConstraintBasicCompulsoryTime><Weight_Percentage>100</Weight_Percentage><Active>true</Active></ConstraintBasicCompulsoryTime>\n");
    for (i, (s, a, _)) in seances.iter().enumerate() {
        let _ = writeln!(
            o,
            "<ConstraintActivityPreferredStartingTime><Weight_Percentage>100</Weight_Percentage><Activity_Id>{}</Activity_Id><Preferred_Day>{}</Preferred_Day><Preferred_Hour>{}</Preferred_Hour><Permanently_Locked>true</Permanently_Locked><Active>true</Active></ConstraintActivityPreferredStartingTime>",
            i + 1,
            JOURS[usize::from(s.jour - 1)],
            libelles[*a]
        );
    }
    o.push_str("</Time_Constraints_List>\n<Space_Constraints_List>\n<ConstraintBasicCompulsorySpace><Weight_Percentage>100</Weight_Percentage><Active>true</Active></ConstraintBasicCompulsorySpace>\n");
    for (i, (s, ..)) in seances.iter().enumerate() {
        if let Some(r) = &s.salle {
            let _ = writeln!(
                o,
                "<ConstraintActivityPreferredRoom><Weight_Percentage>100</Weight_Percentage><Activity_Id>{}</Activity_Id><Room>{}</Room><Permanently_Locked>true</Permanently_Locked><Active>true</Active></ConstraintActivityPreferredRoom>",
                i + 1,
                x(r)
            );
        }
    }
    o.push_str("</Space_Constraints_List>\n</fet>\n");
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(t: &str) -> NaiveTime {
        lire_heure(t).unwrap()
    }

    fn grille() -> Vec<(NaiveTime, NaiveTime)> {
        vec![(h("8:00"), h("9:00")), (h("9:00"), h("10:00")), (h("10:00"), h("11:00"))]
    }

    fn seance(jour: u8, debut: &str, fin: &str) -> SeanceExterne {
        SeanceExterne {
            classes: vec!["6A".into()],
            sous_groupe: None,
            matiere: "Maths & logique".into(),
            profs: vec!["Exemple Alice".into()],
            jour,
            debut: h(debut),
            fin: h(fin),
            salle: Some("S101".into()),
            semaine: Semaine::Toutes,
        }
    }

    fn projet() -> ProjetEdt {
        ProjetEdt {
            classes: vec!["6A".into(), "6B <bis>".into()],
            profs: vec![ProfExterne {
                nom: "Exemple Alice".into(),
                courriel: "alice@exemple.test".into(),
            }],
            matieres: vec!["Maths & logique".into()],
            salles: vec![SalleExterne {
                nom: "S101".into(),
                capacite: Some(30),
            }],
            seances: vec![seance(1, "8:00", "10:00"), seance(4, "10:00", "11:00")],
            ignores: vec![],
        }
    }

    #[test]
    fn aller_retour_asc() {
        let p = projet();
        let lu = lire_asc(&ecrire_asc(&p, &grille())).unwrap();
        assert_eq!(lu.classes, p.classes);
        assert_eq!(lu.profs, p.profs);
        assert_eq!(lu.matieres, p.matieres);
        assert_eq!(lu.salles, p.salles);
        assert_eq!(lu.seances, p.seances);
        assert!(lu.ignores.is_empty());
    }

    #[test]
    fn aller_retour_fet() {
        let p = projet();
        let lu = lire_fet(&ecrire_fet(&p, &grille())).unwrap();
        assert_eq!(lu.matieres, p.matieres);
        assert_eq!(lu.salles, p.salles);
        assert_eq!(lu.seances, p.seances);
        // FET ne porte pas les courriels, et ses classes viennent des activités.
        assert_eq!(lu.profs[0].nom, "Exemple Alice");
        assert_eq!(lu.classes, vec!["6A".to_string()]);
        assert!(lu.ignores.is_empty());
    }

    #[test]
    fn asc_cartes_par_periode_groupes_et_semaines() {
        let xml = r#"<timetable>
<periods><period period="1" starttime="8:00" endtime="9:00"/><period period="2" starttime="9:00" endtime="10:00"/></periods>
<subjects><subject id="m" name="SVT"/></subjects>
<teachers><teacher id="p" name="Exemple Bob"/></teachers>
<classes><class id="c" name="5B"/></classes>
<groups><group id="g1" name="Groupe 1" classid="c" entireclass="0"/></groups>
<lessons><lesson id="l" subjectid="m" classids="c" teacherids="p" groupids="g1" periodspercard="2"/></lessons>
<cards><card lessonid="l" period="1" days="01000" weeks="10"/><card lessonid="l" period="2" days="01000" weeks="10"/></cards>
</timetable>"#;
        let p = lire_asc(xml).unwrap();
        assert_eq!(p.seances.len(), 1);
        let s = &p.seances[0];
        assert_eq!((s.jour, s.debut, s.fin), (2, h("8:00"), h("10:00")));
        assert_eq!(s.semaine, Semaine::A);
        assert_eq!(s.sous_groupe.as_deref(), Some("Groupe 1"));
    }

    #[test]
    fn fet_non_place_ecarte_et_dit() {
        let xml = r#"<fet><Days_List><Day><Name>Lundi</Name></Day></Days_List>
<Hours_List><Hour><Name>8h00</Name></Hour><Hour><Name>9h00</Name></Hour></Hours_List>
<Activities_List><Activity><Subject>EPS</Subject><Students>4C</Students><Duration>1</Duration><Id>1</Id></Activity></Activities_List></fet>"#;
        let p = lire_fet(xml).unwrap();
        assert!(p.seances.is_empty());
        assert_eq!(p.ignores.len(), 1);
    }

    #[test]
    fn csv_fet_regroupe_les_heures_jointives() {
        let csv = "\"Activity Id\",\"Day\",\"Hour\",\"Students Sets\",\"Subject\",\"Teachers\",\"Activity Tags\",\"Room\",\"Comments\"\n\
\"1\",\"Monday\",\"08:00\",\"6A\",\"Maths, algèbre\",\"Exemple Alice\",\"\",\"S101\",\"\"\n\
\"1\",\"Monday\",\"09:00\",\"6A\",\"Maths, algèbre\",\"Exemple Alice\",\"\",\"S101\",\"\"\n";
        let p = lire_fet_csv(csv).unwrap();
        assert_eq!(p.seances.len(), 1);
        assert_eq!((p.seances[0].debut, p.seances[0].fin), (h("8:00"), h("10:00")));
        assert_eq!(p.seances[0].matiere, "Maths, algèbre");
    }

    #[test]
    fn refus_nets() {
        assert_eq!(lire_asc("  "), Err(ErreurEdt::Vide));
        assert!(matches!(lire_asc("<fet/>"), Err(ErreurEdt::Format(_))));
        assert!(matches!(lire_fet("<timetable/>"), Err(ErreurEdt::Format(_))));
        assert!(matches!(lire_fet_csv("a,b\n1,2"), Err(ErreurEdt::Format(_))));
        assert!(matches!(
            lire_asc("<!DOCTYPE x [<!ENTITY a \"b\">]><timetable/>"),
            Err(ErreurEdt::Xml(_))
        ));
    }
}
