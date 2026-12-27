//! Contrat d'un fournisseur de modèle côté cœur IA (socle 30, lot CH4a), **sans réseau** : le cœur ne connaît qu'un trait et deux
//! implémentations pures, le fournisseur **nul** (toujours indisponible) et le fournisseur **simulé** (réponses canoniques déterministes
//! pour les tests, les évaluations et la démonstration sans modèle réel). L'adaptateur réel (Mistral, lot CH8) vit dans
//! `ent-ia-fournisseurs` et implémente ce même contrat ; il est branché par l'appelant, jamais ici (aucun réseau dans ce crate).
//!
//! Règles : l'erreur d'un fournisseur ne remonte jamais à l'utilisateur (code neutre, R-CH13) ; aucun repli vers un autre fournisseur
//! (R-CH21) ; la clé de réponse du simulé est l'empreinte de la fiche de contexte, de sorte que mêmes entrées ⇒ mêmes sorties.

use std::future::Future;
use std::pin::Pin;

/// Rôle d'un message envoyé au modèle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleModele {
    Systeme,
    Utilisateur,
}

#[derive(Clone, PartialEq, Eq)]
pub struct MessageModele {
    pub role: RoleModele,
    pub contenu: String,
}

// Le contenu peut porter des données d'élèves : jamais dans `Debug`.
impl std::fmt::Debug for MessageModele {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MessageModele")
            .field("role", &self.role)
            .field(
                "contenu",
                &format_args!("[{} car.]", self.contenu.chars().count()),
            )
            .finish()
    }
}

/// Demande déjà autorisée et minimisée par le cœur.
#[derive(Debug, Clone)]
pub struct RequeteModele {
    pub tache_code: &'static str,
    pub messages: Vec<MessageModele>,
    pub max_jetons_sortie: u32,
}

impl RequeteModele {
    /// Empreinte stable de la fiche de contexte (tâche + messages) : clé du fournisseur simulé et du journal.
    pub fn empreinte(&self) -> String {
        empreinte_texte(
            self.tache_code,
            self.messages.iter().map(|m| m.contenu.as_str()),
        )
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ReponseModele {
    pub texte: String,
    pub jetons_entree: u32,
    pub jetons_sortie: u32,
    /// La réponse a été coupée par la limite de jetons (`finish_reason = length`).
    pub tronquee: bool,
}

impl std::fmt::Debug for ReponseModele {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReponseModele")
            .field(
                "texte",
                &format_args!("[{} car.]", self.texte.chars().count()),
            )
            .field("jetons_entree", &self.jetons_entree)
            .field("jetons_sortie", &self.jetons_sortie)
            .finish()
    }
}

/// Le cœur ne distingue qu'une chose : le modèle a répondu ou non. Le détail (panne, quota, clé) reste dans les journaux techniques.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErreurModele {
    Indisponible,
}

pub type ReponseFuture<'a> =
    Pin<Box<dyn Future<Output = Result<ReponseModele, ErreurModele>> + Send + 'a>>;

/// Un fournisseur de modèle.
pub trait Fournisseur: Send + Sync {
    /// Code stable (liste blanche du code, journal).
    fn code(&self) -> &'static str;
    fn completer<'a>(&'a self, requete: &'a RequeteModele) -> ReponseFuture<'a>;
}

/// Aucun modèle : toujours indisponible. C'est le comportement par défaut tant qu'aucun fournisseur n'est branché.
#[derive(Debug, Default, Clone, Copy)]
pub struct FournisseurNul;

impl Fournisseur for FournisseurNul {
    fn code(&self) -> &'static str {
        "nul"
    }
    fn completer<'a>(&'a self, _requete: &'a RequeteModele) -> ReponseFuture<'a> {
        Box::pin(async { Err(ErreurModele::Indisponible) })
    }
}

/// Fournisseur simulé : rend une réponse canonique **déterministe**. Cherche d'abord l'empreinte exacte de la demande, puis la réponse
/// par défaut de la tâche (`*`) ; sans réponse prévue, il est indisponible (comme un vrai fournisseur en panne), jamais d'invention.
#[derive(Debug, Default, Clone)]
pub struct FournisseurSimule {
    /// `(tache_code, cle, texte)` ; `cle` = empreinte hexadécimale ou `*`.
    reponses: Vec<(String, String, String)>,
}

/// Réponses canoniques embarquées (évaluations, démonstration). Format : une ligne `tache<TAB>cle<TAB>texte`, `#` = commentaire,
/// `\n` dans le texte = saut de ligne.
const CANONIQUES: &str = include_str!("../evals/simule/canoniques.txt");

impl FournisseurSimule {
    pub fn vide() -> Self {
        Self::default()
    }

    /// Les réponses canoniques du dépôt.
    pub fn canonique() -> Self {
        Self::depuis_texte(CANONIQUES)
    }

    pub fn depuis_texte(texte: &str) -> Self {
        let mut reponses = Vec::new();
        for ligne in texte.lines() {
            let ligne = ligne.trim_end();
            if ligne.is_empty() || ligne.starts_with('#') {
                continue;
            }
            let mut champs = ligne.splitn(3, '\t');
            if let (Some(t), Some(c), Some(r)) = (champs.next(), champs.next(), champs.next()) {
                reponses.push((t.to_string(), c.to_string(), r.replace("\\n", "\n")));
            }
        }
        Self { reponses }
    }

    pub fn avec(mut self, tache: &str, cle: &str, texte: &str) -> Self {
        self.reponses
            .push((tache.to_string(), cle.to_string(), texte.to_string()));
        self
    }

    fn chercher(&self, requete: &RequeteModele) -> Option<&str> {
        let empreinte = requete.empreinte();
        let de_la_tache = || {
            self.reponses
                .iter()
                .filter(|(t, _, _)| t == requete.tache_code)
        };
        de_la_tache()
            .find(|(_, c, _)| *c == empreinte)
            .or_else(|| de_la_tache().find(|(_, c, _)| c == "*"))
            .map(|(_, _, r)| r.as_str())
    }
}

impl Fournisseur for FournisseurSimule {
    fn code(&self) -> &'static str {
        "simule"
    }
    fn completer<'a>(&'a self, requete: &'a RequeteModele) -> ReponseFuture<'a> {
        let resultat = self.chercher(requete).map(|texte| ReponseModele {
            texte: texte.to_string(),
            jetons_entree: estimer_jetons(requete.messages.iter().map(|m| m.contenu.as_str())),
            jetons_sortie: estimer_jetons(std::iter::once(texte)),
            tronquee: false,
        });
        Box::pin(async move { resultat.ok_or(ErreurModele::Indisponible) })
    }
}

/// Estimation grossière (4 caractères par jeton) : sert au budget et au journal du simulé, jamais à la facturation.
pub fn estimer_jetons<'a>(textes: impl Iterator<Item = &'a str>) -> u32 {
    let car: usize = textes.map(|t| t.chars().count()).sum();
    car.div_ceil(4).min(u32::MAX as usize) as u32
}

/// FNV-1a 64 bits en hexadécimal : empreinte de reproductibilité (clé de test), **pas** une fonction de sécurité.
fn empreinte_texte<'a>(tache: &str, textes: impl Iterator<Item = &'a str>) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut octets = |b: &[u8]| {
        for x in b {
            h ^= u64::from(*x);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= 0xff; // séparateur
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    octets(tache.as_bytes());
    for t in textes {
        octets(t.as_bytes());
    }
    format!("{h:016x}")
}
