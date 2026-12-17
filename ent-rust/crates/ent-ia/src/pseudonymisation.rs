//! Pseudonymisation d'une requête au modèle (lot CH4b) : les noms deviennent des jetons stables (`ELEVE_1`, `RESP_1`, `PROF_2`) le temps
//! d'un appel. La table de correspondance vit **en mémoire de la requête** et n'est jamais persistée pour une tâche immédiate.
//!
//! Limite assumée (à écrire dans la notice) : la pseudonymisation **n'anonymise pas** ; le contexte peut encore identifier une personne.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenrePersonne {
    Eleve,
    Responsable,
    Personnel,
}

impl GenrePersonne {
    const fn prefixe(self) -> &'static str {
        match self {
            Self::Eleve => "ELEVE",
            Self::Responsable => "RESP",
            Self::Personnel => "PROF",
        }
    }
}

/// Jeton rendu pour un nom qu'on ne retrouve pas dans la portée de la personne : ne révèle pas s'il existe ailleurs.
pub const PERSONNE_INCONNUE: &str = "PERSONNE_INCONNUE";

#[derive(Debug, Default, Clone)]
pub struct Pseudonymes {
    /// (jeton, nom d'origine)
    entrees: Vec<(String, String)>,
    compteurs: HashMap<&'static str, u32>,
}

/// Résultat de la recherche d'un nom saisi dans la portée de la personne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Unique,
    /// Plusieurs personnes portent ce nom : on pose une question de désambiguïsation, **sans modèle**.
    Ambigu(usize),
    /// Aucune dans la portée : `PERSONNE_INCONNUE`, sans dire si elle existe ailleurs.
    Inconnu,
}

pub fn resoudre(nb_correspondances_dans_la_portee: usize) -> Resolution {
    match nb_correspondances_dans_la_portee {
        0 => Resolution::Inconnu,
        1 => Resolution::Unique,
        n => Resolution::Ambigu(n),
    }
}

fn est_mot(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Pseudonymes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Jeton d'un nom (le même nom rend toujours le même jeton pendant l'appel).
    pub fn jeton(&mut self, genre: GenrePersonne, nom: &str) -> String {
        let nom = nom.trim();
        if let Some((j, _)) = self
            .entrees
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(nom) || n.to_lowercase() == nom.to_lowercase())
        {
            return j.clone();
        }
        let c = self.compteurs.entry(genre.prefixe()).or_insert(0);
        *c += 1;
        let jeton = format!("{}_{}", genre.prefixe(), c);
        self.entrees.push((jeton.clone(), nom.to_owned()));
        jeton
    }

    pub fn jetons(&self) -> impl Iterator<Item = &str> {
        self.entrees.iter().map(|(j, _)| j.as_str())
    }

    pub fn connait(&self, jeton: &str) -> bool {
        self.entrees.iter().any(|(j, _)| j == jeton)
    }

    /// Remplace chaque nom connu par son jeton (mots entiers, sans tenir compte de la casse ; les noms les plus longs d'abord).
    pub fn pseudonymiser(&self, texte: &str) -> String {
        let mut noms: Vec<&(String, String)> = self.entrees.iter().collect();
        noms.sort_by_key(|(_, n)| std::cmp::Reverse(n.chars().count()));
        let mut sortie = texte.to_owned();
        for (jeton, nom) in noms {
            sortie = remplacer_mots(&sortie, nom, jeton);
        }
        sortie
    }

    /// Remet les noms à la place des jetons dans une sortie **déjà validée** (les jetons inconnus ont été rejetés avant).
    pub fn restituer(&self, texte: &str) -> String {
        let mut jetons: Vec<&(String, String)> = self.entrees.iter().collect();
        // `ELEVE_10` avant `ELEVE_1`.
        jetons.sort_by_key(|(j, _)| std::cmp::Reverse(j.len()));
        let mut sortie = texte.to_owned();
        for (jeton, nom) in jetons {
            sortie = remplacer_mots_exact(&sortie, jeton, nom);
        }
        sortie
    }
}

fn remplacer_mots(texte: &str, cherche: &str, par: &str) -> String {
    remplacer(texte, cherche, par, true)
}

fn remplacer_mots_exact(texte: &str, cherche: &str, par: &str) -> String {
    remplacer(texte, cherche, par, false)
}

fn remplacer(texte: &str, cherche: &str, par: &str, insensible: bool) -> String {
    if cherche.is_empty() {
        return texte.to_owned();
    }
    let t: Vec<char> = texte.chars().collect();
    let c: Vec<char> = cherche.chars().collect();
    let egal = |a: char, b: char| {
        if insensible {
            a.to_lowercase().eq(b.to_lowercase())
        } else {
            a == b
        }
    };
    let mut out = String::with_capacity(texte.len());
    let mut i = 0;
    while i < t.len() {
        let fin = i + c.len();
        let correspond = fin <= t.len()
            && t[i..fin].iter().zip(&c).all(|(a, b)| egal(*a, *b))
            && (i == 0 || !est_mot(t[i - 1]))
            && (fin == t.len() || !est_mot(t[fin]));
        if correspond {
            out.push_str(par);
            i = fin;
        } else {
            out.push(t[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jetons_stables_et_distincts() {
        let mut p = Pseudonymes::new();
        let a = p.jeton(GenrePersonne::Eleve, "Léa Martin");
        let b = p.jeton(GenrePersonne::Eleve, "Tom Durand");
        let c = p.jeton(GenrePersonne::Responsable, "Lily Martin");
        assert_eq!(
            (a.as_str(), b.as_str(), c.as_str()),
            ("ELEVE_1", "ELEVE_2", "RESP_1")
        );
        assert_eq!(p.jeton(GenrePersonne::Eleve, "léa martin"), "ELEVE_1");
        assert!(p.connait("RESP_1") && !p.connait("RESP_2"));
    }

    #[test]
    fn remplace_les_mots_entiers_et_restitue() {
        let mut p = Pseudonymes::new();
        p.jeton(GenrePersonne::Eleve, "Léa");
        p.jeton(GenrePersonne::Eleve, "Léa Martin");
        let t = p.pseudonymiser("Léa Martin est absente ; Léanore et léa aussi.");
        assert_eq!(t, "ELEVE_2 est absente ; Léanore et ELEVE_1 aussi.");
        assert_eq!(p.restituer("ELEVE_2 et ELEVE_1"), "Léa Martin et Léa");
    }

    #[test]
    fn dix_jetons_ne_se_melangent_pas() {
        let mut p = Pseudonymes::new();
        for i in 1..=10 {
            p.jeton(GenrePersonne::Eleve, &format!("Nom{i}"));
        }
        assert_eq!(p.restituer("ELEVE_10 puis ELEVE_1"), "Nom10 puis Nom1");
    }

    #[test]
    fn resolution_des_noms() {
        assert_eq!(resoudre(0), Resolution::Inconnu);
        assert_eq!(resoudre(1), Resolution::Unique);
        assert_eq!(resoudre(3), Resolution::Ambigu(3));
    }
}
