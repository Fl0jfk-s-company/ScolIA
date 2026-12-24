//! Validation de la sortie d'un modèle avant tout affichage (socle 30, lot CH4b ; R-CH5, R-CH48, IA-P5).
//!
//! Une réponse n'est montrée que si : (1) tout **jeton** de personne qu'elle emploie a été donné au modèle ; (2) tout **nombre** qu'elle
//! contient figure dans les sources (une réponse qui invente un chiffre ou une date est **rejetée**, pas corrigée) ; (3) elle est rendue
//! **sûre** : aucune balise HTML, aucun lien externe (le texte du lien reste), longueur bornée. Sinon l'appelant retombe sur la réponse
//! déterministe.

use crate::pseudonymisation::Pseudonymiseur;

/// Longueur maximale d'une réponse affichée, en caractères.
pub const LONGUEUR_MAX: usize = 4000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejet {
    Vide,
    TropLongue,
    /// Un jeton de personne que le modèle n'avait pas reçu (invention ou fuite d'un autre contexte).
    JetonInconnu(String),
    /// Un nombre ou une date absents des sources (R-CH5).
    NombreAbsentDesSources(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortieValidee {
    /// Texte rendu sûr, **encore pseudonymisé** : l'appelant restitue les noms ensuite ([`Pseudonymiseur::restituer`]).
    pub texte: String,
    pub liens_supprimes: u32,
    pub balises_supprimees: u32,
}

fn est_jeton_forme(mot: &str) -> bool {
    // ELEVE_12, RESP_1, PROF_3, NOM_2, PERSONNE_INCONNUE
    if mot == "PERSONNE_INCONNUE" {
        return true;
    }
    mot.split_once('_').is_some_and(|(p, n)| {
        matches!(p, "ELEVE" | "RESP" | "PROF" | "NOM")
            && !n.is_empty()
            && n.chars().all(|c| c.is_ascii_digit())
    })
}

fn jetons_du_texte(texte: &str) -> Vec<String> {
    texte
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|m| est_jeton_forme(m))
        .map(str::to_string)
        .collect()
}

/// Nombres d'un texte : suites de chiffres, avec séparateur décimal éventuel (`12,5` ou `12.5`), sans le zéro de tête significatif
/// (`03` = `3`). Les jetons de personnes (`ELEVE_1`) et les numéros de liste en début de ligne sont ignorés.
pub fn nombres(texte: &str) -> Vec<String> {
    let mut res = Vec::new();
    for ligne in texte.lines() {
        let mut l = ligne.trim_start();
        // numéro de liste « 1. » ou « 1) »
        let n: usize = l.chars().take_while(char::is_ascii_digit).count();
        if n > 0 && n <= 2 && l[n..].starts_with(['.', ')']) && l[n + 1..].starts_with(' ') {
            l = &l[n + 1..];
        }
        let sans_jetons: String = l
            .split(' ')
            .map(|m| {
                let coeur = m.trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
                if est_jeton_forme(coeur) {
                    ""
                } else {
                    m
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let c: Vec<char> = sans_jetons.chars().collect();
        let mut i = 0;
        while i < c.len() {
            if c[i].is_ascii_digit() {
                let mut j = i;
                while j < c.len()
                    && (c[j].is_ascii_digit()
                        || (matches!(c[j], ',' | '.')
                            && c.get(j + 1).is_some_and(char::is_ascii_digit)))
                {
                    j += 1;
                }
                let brut: String = c[i..j].iter().collect::<String>().replace(',', ".");
                res.push(normaliser_nombre(&brut));
                i = j;
            } else {
                i += 1;
            }
        }
    }
    res
}

fn normaliser_nombre(brut: &str) -> String {
    match brut.split_once('.') {
        Some((e, d)) => {
            let e = e.trim_start_matches('0');
            let d = d.trim_end_matches('0');
            let e = if e.is_empty() { "0" } else { e };
            if d.is_empty() {
                e.to_string()
            } else {
                format!("{e}.{d}")
            }
        }
        None => {
            let e = brut.trim_start_matches('0');
            if e.is_empty() { "0" } else { e }.to_string()
        }
    }
}

/// Retire les liens externes (le texte d'un lien Markdown est gardé) et les balises HTML ; rend le nombre de chacun.
pub fn rendre_sur(texte: &str) -> (String, u32, u32) {
    let mut liens = 0;
    let mut balises = 0;
    // Liens Markdown [texte](url) -> texte
    let mut sans_md = String::with_capacity(texte.len());
    let c: Vec<char> = texte.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '[' {
            if let Some(fin_txt) = c[i..].iter().position(|x| *x == ']') {
                let k = i + fin_txt;
                if c.get(k + 1) == Some(&'(') {
                    if let Some(fin_url) = c[k..].iter().position(|x| *x == ')') {
                        sans_md.extend(&c[i + 1..k]);
                        liens += 1;
                        i = k + fin_url + 1;
                        continue;
                    }
                }
            }
        }
        sans_md.push(c[i]);
        i += 1;
    }
    // Adresses nues
    let mut sans_url = Vec::new();
    for mot in sans_md.split_inclusive(char::is_whitespace) {
        let m = mot.trim_start_matches(['(', '<', '"', '\'']).to_lowercase();
        if m.starts_with("http://")
            || m.starts_with("https://")
            || m.starts_with("www.")
            || m.starts_with("ftp://")
            || m.starts_with("javascript:")
            || m.starts_with("data:")
            || m.starts_with("mailto:")
        {
            liens += 1;
            sans_url.push(if mot.ends_with('\n') { "\n" } else { " " }.to_string());
        } else {
            sans_url.push(mot.to_string());
        }
    }
    let sans_url: String = sans_url.concat();
    // Balises HTML : de « < » à « > »; un « < » orphelin est retiré aussi.
    let mut res = String::with_capacity(sans_url.len());
    let mut dans_balise = false;
    for ch in sans_url.chars() {
        match (ch, dans_balise) {
            ('<', false) => {
                dans_balise = true;
                balises += 1;
            }
            ('>', true) => dans_balise = false,
            (_, true) => {}
            ('>', false) => {}
            (x, false) => res.push(x),
        }
    }
    (res.trim().to_string(), liens, balises)
}

/// Valide une sortie de modèle contre ses sources (les textes des vues **tels que donnés au modèle**) et la table de jetons.
pub fn valider(
    sortie: &str,
    sources: &[&str],
    pseudo: &Pseudonymiseur,
) -> Result<SortieValidee, Rejet> {
    if sortie.trim().is_empty() {
        return Err(Rejet::Vide);
    }
    if sortie.chars().count() > LONGUEUR_MAX * 2 {
        return Err(Rejet::TropLongue);
    }
    for j in jetons_du_texte(sortie) {
        if !pseudo.est_jeton_connu(&j) {
            return Err(Rejet::JetonInconnu(j));
        }
    }
    let (texte, liens_supprimes, balises_supprimees) = rendre_sur(sortie);
    let connus: std::collections::HashSet<String> =
        sources.iter().flat_map(|s| nombres(s)).collect();
    for n in nombres(&texte) {
        if !connus.contains(&n) {
            return Err(Rejet::NombreAbsentDesSources(n));
        }
    }
    if texte.is_empty() {
        return Err(Rejet::Vide);
    }
    if texte.chars().count() > LONGUEUR_MAX {
        return Err(Rejet::TropLongue);
    }
    Ok(SortieValidee {
        texte,
        liens_supprimes,
        balises_supprimees,
    })
}
