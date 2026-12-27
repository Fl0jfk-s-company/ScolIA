//! # Brique `visio` (socle 33, D-026)
//!
//! Conception : `docs/socles/33_VISIO.md` et `docs/socles/PERSONAS_33.md` (en cas de contradiction, le §30 l'emporte).
//! Lot **VI0/VI1a** : partie **pure** de la brique, sans base ni réseau.
//!
//! * [`vocab`] : vocabulaire fermé (contextes, rôles, états, causes, §7, §24) ;
//! * [`cadres`] : cadre de chaque contexte (§8.2) ;
//! * [`regles`] : règles R-VI1 à R-VI42 qui se calculent sans base (entrée, jeton, composition, fermeture,
//!   modération, enregistrement, présence, conservation) ;
//! * [`port`] : le port `visio` (§6.3, §11.3) : le serveur média est remplaçable, la crate n'en dépend pas.
//!
//! Le dépôt (migration 2660, RLS) et les routes viennent aux lots VI1 suivants.

pub mod cadres;
pub mod enregistrement;
pub mod livekit;
pub mod port;
pub mod service;
#[cfg(any(test, feature = "simule"))]
pub mod simule;
pub mod regles;
pub mod vocab;

pub use cadres::{cadre, Cadre};
pub use port::{DemandeJeton, DroitsMedia, JetonMedia, ServeurMedia};
pub use regles::Refus;
pub use vocab::{CauseFermeture, Contexte, EtatSalle, Qualite, RoleSalle, StatutPresence};
