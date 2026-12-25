//! Textes des courriers, convocations et listes (audit « Bulletins et documents », partie 4).
//!
//! Module pur : un [`Modele`] porte le texte, les champs et les tableaux attendus ; [`composer`]
//! le remplit avec des [`Valeurs`] fournies par les modules. La mise en page (style, logo, en-tête)
//! appartient au moteur de documents : ce module ne produit que des blocs de texte.
//!
//! ## Écriture d'un texte
//! Les blocs sont séparés par une ligne vide.
//! * `## Titre` : sous-titre ;
//! * `- élément` : liste ; `[] élément` : cases à cocher ;
//! * `= Libellé : {champ}` : champs (une ligne dont le champ est vide disparaît) ;
//! * `> texte` : encadré ; `@table cle` : tableau ; `@lignes 4` : lignes à remplir ;
//! * `--- Titre` : coupon à détacher (jusqu'à la ligne vide) ; `@saut` : saut de page ;
//! * `?champ ` en tête de ligne : ligne gardée si le champ est rempli ; `?!champ ` : s'il est vide.
//!
//! Le texte est découpé **avant** le remplacement des champs : une valeur saisie n'est jamais
//! interprétée comme de la mise en forme.

mod modeles;
mod rendu;

pub use modeles::{modele, MODELES};
pub use rendu::{contenu, contenu_fige, Entete};

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Domaine {
    Assiduite,
    Discipline,
    Conseils,
    Stages,
    Personnel,
    Listes,
    Scolarite,
    Finances,
    Inscription,
}

impl Domaine {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::Assiduite => "Assiduité",
            Self::Discipline => "Discipline",
            Self::Conseils => "Conseils et orientation",
            Self::Stages => "Stages, sorties et examens",
            Self::Personnel => "Personnel",
            Self::Listes => "Listes et impressions",
            Self::Scolarite => "Scolarité et courrier",
            Self::Finances => "Frais de scolarité",
            Self::Inscription => "Inscription et réinscription",
        }
    }
}

/// Famille de mise en page (reprise par le moteur de documents).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Forme {
    Attestation,
    Lettre,
    Convocation,
    Formulaire,
    Contrat,
    Releve,
    Liste,
}

/// Un champ à remplir.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Champ {
    pub cle: &'static str,
    pub libelle: &'static str,
    /// Sans lui, le document n'est pas produit.
    pub requis: bool,
}

/// Un tableau à remplir.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct TableModele {
    pub cle: &'static str,
    pub colonnes: &'static [&'static str],
}

/// Un document.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Modele {
    pub code: &'static str,
    pub titre: &'static str,
    pub domaine: Domaine,
    pub forme: Forme,
    /// Objet du courrier (peut contenir des champs) ; vide : pas de ligne d'objet.
    pub objet: &'static str,
    pub champs: &'static [Champ],
    pub tables: &'static [TableModele],
    pub corps: &'static str,
    pub signatures: &'static [&'static str],
    /// Passages que l'établissement ne peut pas retirer en réécrivant le texte.
    pub mentions_obligatoires: &'static [&'static str],
    /// Références vérifiées ou citées.
    pub references: &'static [&'static str],
    /// Ce qu'un juriste doit relire avant usage réel ; `None` : rien de juridique.
    pub a_relire: Option<&'static str>,
}

/// Valeurs d'un document.
#[derive(Debug, Clone, Default)]
pub struct Valeurs {
    pub champs: BTreeMap<String, String>,
    pub tables: BTreeMap<String, Vec<Vec<String>>>,
}

impl Valeurs {
    pub fn avec(mut self, cle: &str, valeur: impl Into<String>) -> Self {
        self.mettre(cle, valeur);
        self
    }

    pub fn mettre(&mut self, cle: &str, valeur: impl Into<String>) {
        let v = valeur.into();
        if !v.trim().is_empty() {
            self.champs.insert(cle.to_string(), v);
        }
    }

    pub fn table(mut self, cle: &str, lignes: Vec<Vec<String>>) -> Self {
        self.tables.insert(cle.to_string(), lignes);
        self
    }

    fn lire(&self, cle: &str) -> &str {
        self.champs.get(cle).map(|s| s.trim()).unwrap_or("")
    }
}

/// Réglage d'un établissement pour un document.
#[derive(Debug, Clone, Default)]
pub struct Reglage {
    /// Texte réécrit ; vide : texte fourni.
    pub corps: Option<String>,
    /// Paragraphe propre à l'établissement, ajouté après le texte.
    pub ajout: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Bloc {
    Paragraphe(String),
    SousTitre(String),
    Champs(Vec<(String, String)>),
    Liste(Vec<String>),
    Cases(Vec<String>),
    Encadre(String),
    Tableau {
        colonnes: Vec<String>,
        lignes: Vec<Vec<String>>,
    },
    LignesVides(usize),
    Coupon {
        titre: String,
        lignes: Vec<String>,
    },
    SautDePage,
}

/// Document composé, prêt pour le moteur de mise en page.
#[derive(Debug, Clone, Serialize)]
pub struct Compose {
    pub code: &'static str,
    pub forme: Forme,
    pub titre: String,
    pub objet: Option<String>,
    pub blocs: Vec<Bloc>,
    pub signatures: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Erreur {
    #[error("champs à remplir : {}", .0.join(", "))]
    ChampsManquants(Vec<String>),
    #[error("le texte retire une mention obligatoire : {0}")]
    MentionRetiree(String),
    #[error("champ inconnu dans le texte : {0}")]
    ChampInconnu(String),
    #[error("tableau inconnu dans le texte : {0}")]
    TableInconnue(String),
}

/// Noms des champs cités dans un texte (`{champ}`, `?champ`).
pub fn champs_cites(texte: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for ligne in texte.lines() {
        if let Some((cle, _)) = condition(ligne) {
            out.insert(cle.trim_start_matches('!').to_string());
        }
        let mut reste = ligne;
        while let Some(i) = reste.find('{') {
            reste = &reste[i + 1..];
            if let Some(j) = reste.find('}') {
                out.insert(reste[..j].to_string());
                reste = &reste[j + 1..];
            }
        }
    }
    out
}

fn condition(ligne: &str) -> Option<(&str, &str)> {
    let reste = ligne.strip_prefix('?')?;
    Some(reste.split_once(' ').unwrap_or((reste, "")))
}

/// Contrôle d'un texte réécrit par un établissement.
pub fn controler_reglage(m: &Modele, r: &Reglage) -> Result<(), Erreur> {
    let Some(corps) = r.corps.as_deref().filter(|c| !c.trim().is_empty()) else {
        return Ok(());
    };
    for cle in champs_cites(corps) {
        if !m.champs.iter().any(|c| c.cle == cle) {
            return Err(Erreur::ChampInconnu(cle));
        }
    }
    for l in corps.lines() {
        if let Some(t) = l.trim().strip_prefix("@table ") {
            if !m.tables.iter().any(|x| x.cle == t.trim()) {
                return Err(Erreur::TableInconnue(t.trim().to_string()));
            }
        }
    }
    for mention in m.mentions_obligatoires {
        if !corps.contains(mention) {
            return Err(Erreur::MentionRetiree((*mention).to_string()));
        }
    }
    Ok(())
}

/// Remplace les `{champ}` en une seule passe : une valeur contenant des accolades reste telle quelle.
fn remplacer(texte: &str, v: &Valeurs) -> String {
    let mut out = String::with_capacity(texte.len());
    let mut reste = texte;
    while let Some(i) = reste.find('{') {
        out.push_str(&reste[..i]);
        let apres = &reste[i + 1..];
        match apres.find('}') {
            Some(j) => {
                out.push_str(v.lire(&apres[..j]));
                reste = &apres[j + 1..];
            }
            None => {
                out.push('{');
                reste = apres;
            }
        }
    }
    out.push_str(reste);
    out
}

fn blocs(m: &Modele, corps: &str, v: &Valeurs) -> Vec<Bloc> {
    let mut out = Vec::new();
    for paquet in corps.split("\n\n") {
        let lignes: Vec<&str> = paquet
            .lines()
            .map(str::trim)
            .filter_map(|l| match condition(l) {
                Some((c, reste)) => {
                    let garde = match c.strip_prefix('!') {
                        Some(cle) => v.lire(cle).is_empty(),
                        None => !v.lire(c).is_empty(),
                    };
                    garde.then_some(reste)
                }
                None => Some(l),
            })
            .filter(|l| !l.is_empty())
            .collect();
        let Some(premiere) = lignes.first() else {
            continue;
        };
        if let Some(t) = premiere.strip_prefix("## ") {
            out.push(Bloc::SousTitre(remplacer(t, v)));
            let reste = lignes[1..].join(" ");
            if !reste.is_empty() {
                out.push(Bloc::Paragraphe(remplacer(&reste, v)));
            }
        } else if premiere.starts_with("- ") {
            out.push(Bloc::Liste(
                lignes
                    .iter()
                    .map(|l| remplacer(l.trim_start_matches("- "), v))
                    .collect(),
            ));
        } else if premiere.starts_with("[] ") {
            out.push(Bloc::Cases(
                lignes
                    .iter()
                    .map(|l| remplacer(l.trim_start_matches("[] "), v))
                    .collect(),
            ));
        } else if premiere.starts_with("= ") {
            let paires: Vec<(String, String)> = lignes
                .iter()
                .filter_map(|l| {
                    let (lib, val) = l.trim_start_matches("= ").split_once(" :")?;
                    let val = val.trim();
                    let rendu = remplacer(val, v);
                    // Champ cité mais vide : la ligne disparaît ; valeur vide écrite : ligne à remplir.
                    (val.is_empty() || !rendu.trim().is_empty()).then(|| (lib.to_string(), rendu))
                })
                .collect();
            if !paires.is_empty() {
                out.push(Bloc::Champs(paires));
            }
        } else if premiere.starts_with("> ") {
            let t: Vec<&str> = lignes.iter().map(|l| l.trim_start_matches("> ")).collect();
            out.push(Bloc::Encadre(remplacer(&t.join(" "), v)));
        } else if let Some(cle) = premiere.strip_prefix("@table ") {
            let cle = cle.trim();
            if let Some(def) = m.tables.iter().find(|t| t.cle == cle) {
                out.push(Bloc::Tableau {
                    colonnes: def.colonnes.iter().map(|c| c.to_string()).collect(),
                    lignes: v.tables.get(cle).cloned().unwrap_or_default(),
                });
            }
        } else if let Some(n) = premiere.strip_prefix("@lignes ") {
            out.push(Bloc::LignesVides(n.trim().parse().unwrap_or(3)));
        } else if *premiere == "@saut" {
            out.push(Bloc::SautDePage);
        } else if let Some(t) = premiere.strip_prefix("--- ") {
            out.push(Bloc::Coupon {
                titre: remplacer(t, v),
                lignes: lignes[1..].iter().map(|l| remplacer(l, v)).collect(),
            });
        } else {
            out.push(Bloc::Paragraphe(remplacer(&lignes.join(" "), v)));
        }
    }
    out
}

/// Remplit un document.
pub fn composer(m: &'static Modele, v: &Valeurs, r: &Reglage) -> Result<Compose, Erreur> {
    let manquants: Vec<String> = m
        .champs
        .iter()
        .filter(|c| c.requis && v.lire(c.cle).is_empty())
        .map(|c| c.libelle.to_string())
        .collect();
    if !manquants.is_empty() {
        return Err(Erreur::ChampsManquants(manquants));
    }
    controler_reglage(m, r)?;
    let corps = r
        .corps
        .as_deref()
        .filter(|c| !c.trim().is_empty())
        .unwrap_or(m.corps);
    let mut blocs = blocs(m, &corps.replace("\r\n", "\n"), v);
    if let Some(a) = r.ajout.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        // Avant le coupon, pour rester dans la lettre ; aucun champ ni mise en forme n'y est lu.
        let i = blocs
            .iter()
            .position(|b| matches!(b, Bloc::Coupon { .. }))
            .unwrap_or(blocs.len());
        blocs.insert(i, Bloc::Paragraphe(a.to_string()));
    }
    let objet = remplacer(m.objet, v);
    Ok(Compose {
        code: m.code,
        forme: m.forme,
        titre: m.titre.to_string(),
        objet: (!objet.is_empty()).then_some(objet),
        blocs,
        signatures: m.signatures.iter().map(|s| s.to_string()).collect(),
    })
}

#[cfg(test)]
mod tests;
