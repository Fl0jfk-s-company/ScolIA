//! Pseudonymisation des personnes dans le texte envoyé à un modèle (socle 30, lot CH4b ; R-CH7, AST « jetons »).
//!
//! Chaque personne de la **portée** de l'appelant reçoit un jeton stable pour la durée d'une demande (`ELEVE_1`, `RESP_1`, `PROF_2`).
//! La table de correspondance vit **en mémoire** de la requête : elle n'est jamais persistée pour une tâche immédiate (une tâche en
//! file la persiste scellée dans CH6b). Le modèle ne voit que les jetons ; la réponse validée est ensuite **restituée** avec les noms.
//!
//! Limite assumée (à écrire dans la notice d'information) : la pseudonymisation **n'anonymise pas**. Le contexte reste un ensemble de
//! faits sur des personnes ; seul le nom est retiré, la fiche reste minimisée par ailleurs.
//!
//! Ambiguïté : un prénom ou un nom seul qui correspond à plusieurs personnes de la portée n'est **jamais** deviné ; l'appelant pose une
//! question de désambiguïsation, **sans modèle**. Un nom introuvable dans la portée devient [`PERSONNE_INCONNUE`], sans révéler s'il
//! existe ailleurs dans l'établissement.

/// Jeton d'un nom introuvable dans la portée de l'appelant.
pub const PERSONNE_INCONNUE: &str = "PERSONNE_INCONNUE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Categorie {
    Eleve,
    Responsable,
    Personnel,
    /// Mot qui peut désigner quelqu'un (prénom ou nom seul) : remplacé, puis restitué **tel que saisi**, jamais complété.
    Saisie,
}

/// Particules et mots-outils d'un nom composé : seuls, ils ne désignent personne.
const PARTICULES: &[&str] = &[
    "des", "les", "aux", "une", "sur", "del", "den", "der", "van", "von", "saint", "sainte",
];

const MOIS: &[&str] = &[
    "janvier", "fevrier", "mars", "avril", "mai", "juin", "juillet", "aout", "septembre",
    "octobre", "novembre", "decembre",
];

/// Occurrences d'un mot de nom qui peuvent désigner une personne : ni particule, ni mois d'une date (« 3 avril »).
fn occurrences_partielles(texte: &[char], partie: &str) -> Vec<usize> {
    if PARTICULES.contains(&partie) {
        return Vec::new();
    }
    let motif: Vec<char> = partie.chars().collect();
    let mut v = occurrences(texte, &motif);
    if MOIS.contains(&partie) {
        v.retain(|i| {
            let avant: String = texte[..*i].iter().collect();
            let avant = avant.trim_end();
            !(avant.ends_with(|c: char| c.is_ascii_digit()) || avant.ends_with("1er"))
        });
    }
    v
}

impl Categorie {
    fn prefixe(self) -> &'static str {
        match self {
            Categorie::Eleve => "ELEVE",
            Categorie::Responsable => "RESP",
            Categorie::Personnel => "PROF",
            Categorie::Saisie => "NOM",
        }
    }
}

struct Entree {
    nom: String,
    norm: String,
    jeton: String,
    /// Mots du nom (normalisés, ≥ 3 caractères) pouvant désigner la personne seuls.
    parties: Vec<String>,
}

/// Un nom partiel qui désigne plusieurs personnes : la demande doit être précisée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ambiguite {
    pub saisie: String,
    pub jetons: Vec<String>,
}

#[derive(Default)]
pub struct Pseudonymiseur {
    entrees: Vec<Entree>,
    compteurs: [u32; 4],
}

// Les noms ne sortent jamais par `Debug`.
impl std::fmt::Debug for Pseudonymiseur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pseudonymiseur")
            .field("personnes", &self.entrees.len())
            .finish()
    }
}

/// Minuscule sans accent, caractère pour caractère (la longueur en caractères est conservée).
fn normaliser_car(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' | 'ì' => 'i',
        'ñ' => 'n',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ÿ' | 'ý' => 'y',
        '’' => '\'',
        autre => autre,
    }
}

pub(crate) fn normaliser(texte: &str) -> String {
    texte.chars().map(normaliser_car).collect()
}

fn est_mot(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Positions (en caractères) des occurrences de `motif` dans `texte`, aux frontières de mot.
fn occurrences(texte: &[char], motif: &[char]) -> Vec<usize> {
    let mut v = Vec::new();
    if motif.is_empty() || motif.len() > texte.len() {
        return v;
    }
    for i in 0..=(texte.len() - motif.len()) {
        if texte[i..i + motif.len()] == *motif
            && (i == 0 || !est_mot(texte[i - 1]))
            && (i + motif.len() == texte.len() || !est_mot(texte[i + motif.len()]))
        {
            v.push(i);
        }
    }
    v
}

fn poser(
    pris: &mut [bool],
    debut: usize,
    len: usize,
    jeton: &str,
    out: &mut Vec<(usize, usize, String)>,
) {
    if pris[debut..debut + len].iter().any(|p| *p) {
        return;
    }
    for p in &mut pris[debut..debut + len] {
        *p = true;
    }
    out.push((debut, len, jeton.to_string()));
}

fn remplacer(original: &[char], mut sortie: Vec<(usize, usize, String)>) -> String {
    sortie.sort_by_key(|(d, _, _)| *d);
    let mut res = String::with_capacity(original.len());
    let mut curseur = 0;
    for (d, l, jeton) in sortie {
        res.extend(&original[curseur..d]);
        res.push_str(&jeton);
        curseur = d + l;
    }
    res.extend(&original[curseur..]);
    res
}

/// Vrai si le texte nomme l'une de ces personnes, en entier ou par un prénom ou un nom seul.
pub fn nomme(noms: &[String], texte: &str) -> bool {
    let norm: Vec<char> = texte.chars().map(normaliser_car).collect();
    noms.iter().any(|nom| {
        let entier: Vec<char> = normaliser(nom.trim()).chars().collect();
        !occurrences(&norm, &entier).is_empty()
            || entier
                .split(|c| !c.is_alphanumeric())
                .filter(|p| p.len() >= 3)
                .any(|p| !occurrences_partielles(&norm, &p.iter().collect::<String>()).is_empty())
    })
}

impl Pseudonymiseur {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entrees.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entrees.is_empty()
    }

    /// Inscrit une personne **de la portée** et rend son jeton ; la même personne rend toujours le même jeton.
    pub fn enregistrer(&mut self, categorie: Categorie, nom: &str) -> String {
        let norm = normaliser(nom.trim());
        if let Some(e) = self.entrees.iter().find(|e| e.norm == norm) {
            return e.jeton.clone();
        }
        let idx = match categorie {
            Categorie::Eleve => 0,
            Categorie::Responsable => 1,
            Categorie::Personnel => 2,
            Categorie::Saisie => 3,
        };
        self.compteurs[idx] += 1;
        let jeton = format!("{}_{}", categorie.prefixe(), self.compteurs[idx]);
        let parties = norm
            .split(|c: char| !c.is_alphanumeric())
            .filter(|p| p.chars().count() >= 3)
            .map(str::to_string)
            .collect();
        self.entrees.push(Entree {
            nom: nom.trim().to_string(),
            norm,
            jeton: jeton.clone(),
            parties,
        });
        jeton
    }

    /// Masque pour l'envoi à un modèle. Un nom **entier** devient le jeton de la personne ; un prénom ou un nom seul devient un jeton
    /// propre à la saisie, restitué tel quel : la réponse ne complète jamais un mot avec le nom de quelqu'un. Seules les personnes
    /// réellement nommées reçoivent un jeton.
    pub fn masquer_noms(&mut self, texte: &str, personnes: &[(Categorie, &str)]) -> String {
        let original: Vec<char> = texte.chars().collect();
        let norm: Vec<char> = original.iter().map(|c| normaliser_car(*c)).collect();
        let mut pris = vec![false; original.len()];
        let mut sortie: Vec<(usize, usize, String)> = Vec::new();
        let mut entiers: Vec<(Vec<char>, Categorie, &str)> = personnes
            .iter()
            .map(|(c, n)| (normaliser(n.trim()).chars().collect(), *c, *n))
            .collect();
        entiers.sort_by_key(|e| std::cmp::Reverse(e.0.len()));
        for (motif, categorie, nom) in &entiers {
            let positions = occurrences(&norm, motif);
            if positions.is_empty() {
                continue;
            }
            let jeton = self.enregistrer(*categorie, nom);
            for i in positions {
                poser(&mut pris, i, motif.len(), &jeton, &mut sortie);
            }
        }
        let mut parties: Vec<String> = entiers
            .iter()
            .flat_map(|(motif, _, _)| {
                motif
                    .split(|c| !c.is_alphanumeric())
                    .filter(|p| p.len() >= 3)
                    .map(|p| p.iter().collect::<String>())
                    .collect::<Vec<_>>()
            })
            .collect();
        parties.sort_unstable();
        parties.dedup();
        for p in &parties {
            let longueur = p.chars().count();
            for i in occurrences_partielles(&norm, p) {
                if pris[i..i + longueur].iter().any(|x| *x) {
                    continue;
                }
                let saisie: String = original[i..i + longueur].iter().collect();
                let jeton = self.enregistrer_saisie(&saisie);
                poser(&mut pris, i, longueur, &jeton, &mut sortie);
            }
        }
        remplacer(&original, sortie)
    }

    fn enregistrer_saisie(&mut self, saisie: &str) -> String {
        let prefixe = Categorie::Saisie.prefixe();
        if let Some(e) = self
            .entrees
            .iter()
            .find(|e| e.nom == saisie && e.jeton.starts_with(prefixe))
        {
            return e.jeton.clone();
        }
        self.compteurs[3] += 1;
        let jeton = format!("{prefixe}_{}", self.compteurs[3]);
        self.entrees.push(Entree {
            nom: saisie.to_string(),
            norm: normaliser(saisie),
            jeton: jeton.clone(),
            parties: Vec::new(),
        });
        jeton
    }

    /// Jetons que le modèle a le droit d'employer.
    pub fn jetons(&self) -> Vec<&str> {
        self.entrees.iter().map(|e| e.jeton.as_str()).collect()
    }

    pub fn est_jeton_connu(&self, jeton: &str) -> bool {
        jeton == PERSONNE_INCONNUE || self.entrees.iter().any(|e| e.jeton == jeton)
    }

    /// Jetons des personnes dont le nom (entier ou en partie) est `saisie`. Un seul = résolu ; plusieurs = ambigu ; aucun = inconnu.
    pub fn resoudre(&self, saisie: &str) -> Vec<&str> {
        let s = normaliser(saisie.trim());
        if s.is_empty() {
            return Vec::new();
        }
        let entier: Vec<&str> = self
            .entrees
            .iter()
            .filter(|e| e.norm == s)
            .map(|e| e.jeton.as_str())
            .collect();
        if !entier.is_empty() {
            return entier;
        }
        self.entrees
            .iter()
            .filter(|e| e.parties.contains(&s))
            .map(|e| e.jeton.as_str())
            .collect()
    }

    /// Remplace chaque nom connu par son jeton. Le nom entier l'emporte sur un nom partiel. Un nom partiel ambigu n'est jamais deviné :
    /// l'appelant reçoit l'ambiguïté et pose la question sans modèle.
    pub fn pseudonymiser(&self, texte: &str) -> Result<String, Ambiguite> {
        let original: Vec<char> = texte.chars().collect();
        let norm: Vec<char> = original.iter().map(|c| normaliser_car(*c)).collect();
        let mut pris = vec![false; original.len()];
        let mut sortie: Vec<(usize, usize, String)> = Vec::new();
        // 1. noms entiers, les plus longs d'abord.
        let mut ordre: Vec<&Entree> = self.entrees.iter().collect();
        ordre.sort_by_key(|e| std::cmp::Reverse(e.norm.chars().count()));
        for e in &ordre {
            let motif: Vec<char> = e.norm.chars().collect();
            for i in occurrences(&norm, &motif) {
                poser(&mut pris, i, motif.len(), &e.jeton, &mut sortie);
            }
        }
        // 2. noms partiels : seulement s'ils désignent une seule personne ; sinon ambiguïté.
        let mut parties: Vec<&str> = self
            .entrees
            .iter()
            .flat_map(|e| e.parties.iter().map(String::as_str))
            .collect();
        parties.sort_unstable();
        parties.dedup();
        for p in parties {
            let motif: Vec<char> = p.chars().collect();
            let positions: Vec<usize> = occurrences(&norm, &motif)
                .into_iter()
                .filter(|i| !pris[*i])
                .collect();
            if positions.is_empty() {
                continue;
            }
            let candidats: Vec<&str> = self
                .entrees
                .iter()
                .filter(|e| e.parties.iter().any(|x| x == p))
                .map(|e| e.jeton.as_str())
                .collect();
            if candidats.len() > 1 {
                let i = positions[0];
                return Err(Ambiguite {
                    saisie: original[i..i + motif.len()].iter().collect(),
                    jetons: candidats.into_iter().map(str::to_string).collect(),
                });
            }
            for i in positions {
                poser(&mut pris, i, motif.len(), candidats[0], &mut sortie);
            }
        }
        Ok(remplacer(&original, sortie))
    }

    /// Remet les noms à la place des jetons dans une réponse **déjà validée** ; `PERSONNE_INCONNUE` devient « une personne inconnue ».
    pub fn restituer(&self, texte: &str) -> String {
        let mut res = texte.replace(
            PERSONNE_INCONNUE,
            "une personne inconnue de votre périmètre",
        );
        let mut ordre: Vec<&Entree> = self.entrees.iter().collect();
        ordre.sort_by_key(|e| std::cmp::Reverse(e.jeton.len()));
        for e in ordre {
            let motif: Vec<char> = e.jeton.chars().collect();
            let chars: Vec<char> = res.chars().collect();
            let mut out = String::new();
            let mut curseur = 0;
            for i in occurrences(&chars, &motif) {
                out.extend(&chars[curseur..i]);
                out.push_str(&e.nom);
                curseur = i + motif.len();
            }
            out.extend(&chars[curseur..]);
            res = out;
        }
        res
    }
}
