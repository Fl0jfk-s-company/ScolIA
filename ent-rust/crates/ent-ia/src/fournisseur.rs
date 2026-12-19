//! Fournisseurs de modèle (lot CH4a) : le trait, le fournisseur **nul** et le fournisseur **simulé**. Aucun réseau ici : les adaptateurs réels
//! (Mistral, lot CH8) vivent dans un crate séparé et ne sont jamais appelés par un test. Le trait est synchrone : l'adaptateur réseau l'exécute
//! sur un fil dédié, hors du contexte de droits de la requête.

use std::collections::HashMap;

/// Ce qu'on envoie au modèle : la tâche, la version des consignes et la fiche de contexte (déjà pseudonymisée et encadrée).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequeteModele {
    pub tache: &'static str,
    pub version_consignes: u16,
    pub fiche: String,
    pub jetons_max: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReponseModele {
    pub texte: String,
    pub jetons_entree: u32,
    pub jetons_sortie: u32,
}

/// Erreur d'un fournisseur : **jamais montrée** à l'utilisateur (code d'incident neutre, R-CH13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErreurFournisseur {
    Indisponible,
    Expire,
}

pub trait Fournisseur {
    fn code(&self) -> &'static str;
    fn completer(&self, requete: &RequeteModele) -> Result<ReponseModele, ErreurFournisseur>;
}

/// Fournisseur absent : renvoie toujours « indisponible » (le déterministe répond seul).
#[derive(Debug, Default, Clone, Copy)]
pub struct FournisseurNul;

impl Fournisseur for FournisseurNul {
    fn code(&self) -> &'static str {
        "nul"
    }
    fn completer(&self, _: &RequeteModele) -> Result<ReponseModele, ErreurFournisseur> {
        Err(ErreurFournisseur::Indisponible)
    }
}

/// Empreinte d'une requête : clé des réponses canoniques du fournisseur simulé (FNV-1a 64 bits, stable, sans dépendance).
pub fn cle_requete(r: &RequeteModele) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in r
        .tache
        .bytes()
        .chain([0])
        .chain(r.version_consignes.to_be_bytes())
        .chain([0])
        .chain(r.fiche.bytes())
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Fournisseur simulé : réponses canoniques par clé de requête, reproductibles (mêmes entrées, mêmes sorties). Sans clé connue : réponse par défaut
/// s'il y en a une, sinon « indisponible ».
#[derive(Debug, Default, Clone)]
pub struct FournisseurSimule {
    reponses: HashMap<String, String>,
    par_defaut: Option<String>,
}

impl FournisseurSimule {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn avec_reponse(mut self, cle: String, texte: &str) -> Self {
        self.reponses.insert(cle, texte.to_owned());
        self
    }
    pub fn avec_defaut(mut self, texte: &str) -> Self {
        self.par_defaut = Some(texte.to_owned());
        self
    }
}

fn estimer(s: &str) -> u32 {
    (s.chars().count() as u32).div_ceil(4)
}

impl Fournisseur for FournisseurSimule {
    fn code(&self) -> &'static str {
        "simule"
    }
    fn completer(&self, r: &RequeteModele) -> Result<ReponseModele, ErreurFournisseur> {
        let texte = self
            .reponses
            .get(&cle_requete(r))
            .or(self.par_defaut.as_ref())
            .ok_or(ErreurFournisseur::Indisponible)?;
        Ok(ReponseModele {
            texte: texte.clone(),
            jetons_entree: estimer(&r.fiche),
            jetons_sortie: estimer(texte),
        })
    }
}
