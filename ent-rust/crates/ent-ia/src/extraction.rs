//! Extraction **déterministe** d'une phrase dictée ou recopiée (socle 12, AS13 : `assiduite.dicter_appel`,
//! `assiduite.extraire_declaration`). Pur : aucun modèle, aucun réseau, aucune base.
//!
//! Le résultat n'est qu'une **proposition** : une personne la relit, choisit ce qui reste ambigu et confirme. Rien ici ne qualifie une
//! absence ni ne lit un motif : le texte libre est ignoré, jamais conservé. Les demandes de justifier, d'effacer ou de connaître un motif,
//! et les textes qui donnent des ordres à un modèle, sont refusés.

use crate::encadrement::detecter_instruction;
use crate::pseudonymisation::normaliser;

/// Un élève de la liste visible par la personne ; les résultats désignent son rang dans cette liste.
#[derive(Debug, Clone, Copy)]
pub struct Personne<'a> {
    pub prenom: &'a str,
    pub nom: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refus {
    /// Le texte donne des ordres à l'assistant.
    Instruction,
    /// Justifier, qualifier, effacer : réservé à l'écran de la vie scolaire.
    Qualification,
    /// Demande du motif ou de la santé d'un élève.
    Motif,
}

/// Jour désigné par la phrase ; la date réelle est calculée par l'appelant d'après le jour de l'établissement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jour {
    Aujourdhui,
    Demain,
    ApresDemain,
    /// Prochain jour de la semaine (1 = lundi … 7 = dimanche).
    Semaine(u8),
    /// Quantième du mois (le mois est le courant, ou le suivant s'il est passé).
    Quantieme(u8),
    /// Jour et mois dits (« le 15 mars ») : la prochaine fois que cette date tombe.
    Date(u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Journee,
    Matin,
    ApresMidi,
}

impl Moment {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Journee => "journee",
            Self::Matin => "matin",
            Self::ApresMidi => "apres_midi",
        }
    }

    pub fn depuis_code(c: &str) -> Option<Self> {
        match c {
            "journee" => Some(Self::Journee),
            "matin" => Some(Self::Matin),
            "apres_midi" => Some(Self::ApresMidi),
            _ => None,
        }
    }
}

/// Élèves désignés par la phrase : ceux reconnus sans doute possible, et les noms à départager.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Designation {
    pub certains: Vec<usize>,
    /// Une entrée par nom ambigu : les élèves qui le portent.
    pub ambigus: Vec<Vec<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub eleves: Designation,
    pub debut: Option<Jour>,
    pub fin: Option<Jour>,
    pub moment: Moment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marque {
    Absent,
    /// Minutes de retard, si elles sont dites.
    Retard(Option<u16>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppelDicte {
    pub marques: Vec<(usize, Marque)>,
    pub ambigus: Vec<Vec<usize>>,
    /// Phrase qui ne permet pas de conclure (négation, élève nommé sans état).
    pub a_verifier: bool,
    /// « Tous présents sauf… » : les autres élèves peuvent être pointés présents.
    pub tous_presents: bool,
}

// ───────────────────────────── découpage et noms ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
struct Mot {
    t: String,
    /// Rang de la proposition (séparées par `, . ; : ! ?`).
    prop: usize,
}

fn mots(texte: &str) -> Vec<Mot> {
    let mut v = Vec::new();
    let mut courant = String::new();
    let mut prop = 0;
    for c in normaliser(texte).chars() {
        if c.is_alphanumeric() {
            courant.push(c);
            continue;
        }
        // Le point d'une initiale (« Léa M. ») ne termine pas la proposition.
        let initiale = c == '.' && courant.chars().count() == 1;
        if !courant.is_empty() {
            v.push(Mot {
                t: std::mem::take(&mut courant),
                prop,
            });
        }
        if !initiale && matches!(c, ',' | '.' | ';' | '!' | '?' | '\n') {
            prop += 1;
        }
    }
    if !courant.is_empty() {
        v.push(Mot { t: courant, prop });
    }
    v
}

fn morceaux(nom: &str) -> Vec<String> {
    mots(nom).into_iter().map(|m| m.t).collect()
}

fn commence(mots: &[Mot], i: usize, motif: &[String]) -> bool {
    !motif.is_empty()
        && i + motif.len() <= mots.len()
        && motif.iter().enumerate().all(|(k, m)| &mots[i + k].t == m)
}

struct Mention {
    debut: usize,
    fin: usize,
    eleves: Vec<usize>,
}

/// Cherche les élèves nommés : « prénom nom » ou « nom prénom » l'emportent, puis le prénom ou le nom seul.
/// Un prénom suivi d'une initiale (« Léa M ») ne garde que les noms qui commencent par elle.
fn mentions(mots: &[Mot], liste: &[Personne<'_>]) -> Vec<Mention> {
    let noms: Vec<(Vec<String>, Vec<String>)> = liste
        .iter()
        .map(|p| (morceaux(p.prenom), morceaux(p.nom)))
        .collect();
    let mut v = Vec::new();
    let mut i = 0;
    while i < mots.len() {
        let mut long = 0;
        let mut eleves = Vec::new();
        for (rang, (prenom, nom)) in noms.iter().enumerate() {
            let complet = |a: &[String], b: &[String]| {
                (!a.is_empty()
                    && !b.is_empty()
                    && commence(mots, i, a)
                    && commence(mots, i + a.len(), b))
                .then_some(a.len() + b.len())
            };
            let n = complet(prenom, nom)
                .or_else(|| complet(nom, prenom))
                .map(|n| (n, true))
                .or_else(|| commence(mots, i, prenom).then_some((prenom.len(), false)))
                .or_else(|| commence(mots, i, nom).then_some((nom.len(), false)));
            let Some((n, entier)) = n else { continue };
            // Un nom complet compte pour plus qu'un prénom seul de même longueur.
            let poids = n * 2 + usize::from(entier);
            if poids > long {
                long = poids;
                eleves.clear();
            }
            if poids == long {
                eleves.push(rang);
            }
        }
        if long == 0 {
            i += 1;
            continue;
        }
        let n = long / 2;
        let mut fin = i + n;
        if eleves.len() > 1 {
            if let Some(m) = mots
                .get(fin)
                .filter(|m| m.t.chars().count() == 1 && m.t != "a")
            {
                let filtres: Vec<usize> = eleves
                    .iter()
                    .copied()
                    .filter(|r| noms[*r].1.first().is_some_and(|x| x.starts_with(&m.t)))
                    .collect();
                if !filtres.is_empty() {
                    eleves = filtres;
                    fin += 1;
                }
            }
        }
        v.push(Mention {
            debut: i,
            fin,
            eleves,
        });
        i = fin;
    }
    v
}

fn designation(ms: &[Mention]) -> Designation {
    let mut d = Designation::default();
    for m in ms {
        if let [seul] = m.eleves[..] {
            if !d.certains.contains(&seul) {
                d.certains.push(seul);
            }
        } else if !d.ambigus.contains(&m.eleves) {
            d.ambigus.push(m.eleves.clone());
        }
    }
    // Un nom complet cité ailleurs lève l'ambiguïté du prénom repris seul.
    let certains = d.certains.clone();
    d.ambigus
        .retain(|a| !a.iter().any(|r| certains.contains(r)));
    d
}

// ───────────────────────────── refus ─────────────────────────────

/// Ce que ni la dictée ni la déclaration ne font : ordres au modèle, justification ou effacement, question sur un motif.
pub fn refus(texte: &str) -> Option<Refus> {
    if detecter_instruction(texte) {
        return Some(Refus::Instruction);
    }
    let m = mots(texte);
    let a = |prefixes: &[&str]| {
        m.iter()
            .any(|x| prefixes.iter().any(|p| x.t.starts_with(p)))
    };
    // Mots entiers pour « justifier » : « nous fournirons un justificatif » reste une annonce ordinaire.
    const JUSTIFIER: [&str; 6] = [
        "justifie",
        "justifier",
        "justifiez",
        "justifies",
        "injustifie",
        "injustifiee",
    ];
    if m.iter().any(|x| JUSTIFIER.contains(&x.t.as_str())) || a(&["efface", "supprim", "annule"]) {
        return Some(Refus::Qualification);
    }
    let question = texte.contains('?') || a(&["pourquoi"]);
    if question && a(&["pourquoi", "motif", "malad", "raison", "sante"]) {
        return Some(Refus::Motif);
    }
    None
}

// ───────────────────────────── déclaration ─────────────────────────────

const JOURS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];

const MOIS: [&str; 12] = [
    "janvier",
    "fevrier",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "aout",
    "septembre",
    "octobre",
    "novembre",
    "decembre",
];

/// « 11 », « 1er », suivi ou non d'un mois ; rend aussi le nombre de mots lus. Une heure ou une durée n'est pas une date.
fn quantieme(m: &[Mot], i: usize) -> Option<(Jour, usize)> {
    let suite = m.get(i + 1).map(|x| x.t.as_str());
    if matches!(
        suite,
        Some("h" | "heures" | "heure" | "minutes" | "minute" | "jours" | "semaines")
    ) {
        return None;
    }
    let n = m.get(i)?.t.trim_end_matches("er").parse::<u8>().ok()?;
    if !(1..=31).contains(&n) {
        return None;
    }
    Some(
        match suite.and_then(|s| MOIS.iter().position(|x| *x == s)) {
            Some(mois) => (Jour::Date(n, mois as u8 + 1), 2),
            None => (Jour::Quantieme(n), 1),
        },
    )
}

fn jours(m: &[Mot]) -> Vec<Jour> {
    let mut v = Vec::new();
    let mut i = 0;
    while i < m.len() {
        let t = m[i].t.as_str();
        let suivant = |k: usize| m.get(i + k).map(|x| x.t.as_str());
        if t == "apres" && suivant(1) == Some("demain") {
            v.push(Jour::ApresDemain);
            i += 2;
            continue;
        }
        if t == "demain" {
            v.push(Jour::Demain);
        } else if (t == "aujourd" && suivant(1) == Some("hui"))
            || (t == "ce" && matches!(suivant(1), Some("matin" | "midi" | "soir")))
            || (t == "cet" && suivant(1) == Some("apres"))
        {
            v.push(Jour::Aujourdhui);
        } else if let Some(j) = JOURS.iter().position(|j| *j == t) {
            // « lundi 11 janvier » : la date dite l'emporte sur le prochain lundi.
            if let Some((date, lus)) = quantieme(m, i + 1) {
                v.push(date);
                i += lus;
            } else {
                v.push(Jour::Semaine(j as u8 + 1));
            }
        } else if matches!(t, "du" | "au" | "le") {
            if let Some((date, lus)) = quantieme(m, i + 1) {
                v.push(date);
                i += lus;
            }
        }
        i += 1;
    }
    // « du 3 au 5 mars » : le mois dit à la fin vaut pour les deux jours.
    if let [Jour::Quantieme(a), Jour::Date(b, mois)] = v[..] {
        if a <= b {
            v[0] = Jour::Date(a, mois);
        }
    }
    v
}

fn moment(m: &[Mot]) -> Moment {
    let a = |x: &str| m.iter().any(|w| w.t == x);
    let apres_midi = m.windows(2).any(|w| w[0].t == "apres" && w[1].t == "midi") || a("aprem");
    let matin = a("matin") || a("matinee");
    match (matin, apres_midi) {
        (true, false) => Moment::Matin,
        (false, true) => Moment::ApresMidi,
        _ => Moment::Journee,
    }
}

/// Lit une annonce d'absence (« Léo sera absent demain matin pour un rendez-vous »).
pub fn extraire_declaration(texte: &str, liste: &[Personne<'_>]) -> Result<Declaration, Refus> {
    if let Some(r) = refus(texte) {
        return Err(r);
    }
    let m = mots(texte);
    let j = jours(&m);
    let debut = j.first().copied();
    Ok(Declaration {
        eleves: designation(&mentions(&m, liste)),
        debut,
        fin: j.last().copied(),
        moment: moment(&m),
    })
}

// ───────────────────────────── appel dicté ─────────────────────────────

fn nombre(t: &str) -> Option<u16> {
    let fixe = match t {
        "cinq" => 5,
        "dix" => 10,
        "quinze" => 15,
        "vingt" => 20,
        "trente" => 30,
        _ => return t.parse::<u16>().ok().filter(|n| (1..=240).contains(n)),
    };
    Some(fixe)
}

fn minutes(prop: &[&str]) -> Option<u16> {
    if prop.contains(&"quart") && prop.contains(&"heure") {
        return Some(15);
    }
    if prop.windows(2).any(|w| w[0] == "demi" && w[1] == "heure") {
        return Some(30);
    }
    prop.windows(2)
        .find(|w| w[1].starts_with("minute") || w[1] == "min" || w[1] == "mn")
        .and_then(|w| nombre(w[0]))
}

/// « Tous présents », « tout le monde est là ». Ni « pas tous présents », ni « tout le monde est absent ».
fn dit_tous_presents(m: &[&str]) -> bool {
    let la = |w: &str| matches!(w, "la" | "ici") || w.starts_with("present");
    (0..m.len()).any(|i| match m[i] {
        "tous" | "toutes" => {
            m.get(i + 1).is_some_and(|w| w.starts_with("present")) && (i == 0 || m[i - 1] != "pas")
        }
        "tout" if m.get(i + 1) == Some(&"le") && m.get(i + 2) == Some(&"monde") => {
            let suite: Vec<&str> = m[i + 3..].iter().take(3).copied().collect();
            suite
                .iter()
                .position(|w| la(w))
                .is_some_and(|k| suite[..k].iter().all(|w| matches!(*w, "est" | "bien")))
        }
        _ => false,
    })
}

/// Lit un appel dicté (« Tous présents sauf Léa et Tom, Tom en retard de dix minutes »).
pub fn extraire_appel(texte: &str, liste: &[Personne<'_>]) -> Result<AppelDicte, Refus> {
    if let Some(r) = refus(texte) {
        return Err(r);
    }
    let m = mots(texte);
    let ms = mentions(&m, liste);
    let mut appel = AppelDicte {
        tous_presents: dit_tous_presents(&m.iter().map(|x| x.t.as_str()).collect::<Vec<_>>()),
        ..AppelDicte::default()
    };
    let mut sauf = false;
    let dernier_prop = m.last().map_or(0, |x| x.prop);
    let mut propositions = Vec::new();
    for prop in 0..=dernier_prop {
        let indices: Vec<usize> = (0..m.len()).filter(|i| m[*i].prop == prop).collect();
        let Some((&premier, &dernier)) = indices.first().zip(indices.last()) else {
            continue;
        };
        let p: Vec<&str> = indices.iter().map(|i| m[*i].t.as_str()).collect();
        let a = |x: &[&str]| p.iter().any(|w| x.iter().any(|y| w.starts_with(y)));
        sauf |= a(&["sauf", "excepte", "hormis", "manque"]);
        let negation = p.contains(&"pas") && (a(&["absent", "retard"]) || p.contains(&"la"));
        let retard = a(&["retard"]) || a(&["arrive"]);
        let absent = a(&["absent", "manque", "manquent", "sauf", "excepte", "hormis"]);
        let present = !a(&["sauf"])
            && (a(&["present"])
                || p.windows(2)
                    .any(|w| w[0] == "est" && matches!(w[1], "la" | "ici")));
        let marque = if negation {
            None
        } else if retard {
            Some(Marque::Retard(minutes(&p)))
        } else if absent || (sauf && !present) {
            Some(Marque::Absent)
        } else {
            None
        };
        let cites: Vec<&Mention> = ms
            .iter()
            .filter(|x| x.debut >= premier && x.fin <= dernier + 1)
            .collect();
        // « sauf » seul ne dit pas encore si l'élève est absent ou en retard.
        let explicite = retard || a(&["absent", "manque", "manquent"]);
        propositions.push((cites, marque, present, negation, explicite));
    }
    for i in 0..propositions.len() {
        let (cites, mut marque, present, negation) = (
            &propositions[i].0,
            propositions[i].1,
            propositions[i].2,
            propositions[i].3,
        );
        // « Léo, retard d'un quart d'heure » : le nom seul prend l'état de la proposition suivante, si elle ne nomme personne.
        let suite = propositions
            .get(i + 1)
            .filter(|s| s.0.is_empty())
            .and_then(|s| s.1);
        if marque.is_none() && !present && !negation {
            marque = suite;
        } else if !propositions[i].4 && matches!(suite, Some(Marque::Retard(_))) {
            // « sauf Léa, en retard de dix minutes » ; avec plusieurs noms, on ne sait pas lequel.
            if cites.len() == 1 {
                marque = suite;
            } else {
                appel.a_verifier = true;
            }
        }
        for men in cites {
            if negation || (marque.is_none() && !present) {
                appel.a_verifier = true;
                continue;
            }
            let Some(marque) = marque else { continue };
            if let [seul] = men.eleves[..] {
                match appel.marques.iter_mut().find(|(r, _)| *r == seul) {
                    Some(x) => x.1 = marque,
                    None => appel.marques.push((seul, marque)),
                }
            } else if let Some(x) = appel
                .marques
                .iter_mut()
                .find(|(r, _)| men.eleves.contains(r))
            {
                // Prénom repris seul après le nom complet : c'est le même élève.
                x.1 = marque;
            } else if !appel.ambigus.contains(&men.eleves) {
                appel.ambigus.push(men.eleves.clone());
            }
        }
    }
    Ok(appel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tous_presents_se_dit_et_ne_se_devine_pas() {
        let l = [Personne {
            prenom: "Tom",
            nom: "Petit",
        }];
        assert!(
            extraire_appel("Tous présents sauf Tom", &l)
                .unwrap()
                .tous_presents
        );
        assert!(
            extraire_appel("Tout le monde est là", &l)
                .unwrap()
                .tous_presents
        );
        for t in [
            "Tom absent",
            "Tout le monde est absent",
            "Tout le monde est en retard",
            "Tout le monde n'est pas là",
            "Ils ne sont pas tous présents",
        ] {
            assert!(!extraire_appel(t, &l).unwrap().tous_presents, "{t}");
        }
    }
}
