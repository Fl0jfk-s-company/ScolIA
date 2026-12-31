//! Socle 8 — brique « notifications » (lots N1 à N4), en module de `ent-db` (voir `contrat.rs`).
//!
//! - `contrat` : `NatureAvisDecl`, `AvisSurEvenement`, types du contrat.
//! - `catalogue` : natures déclarées et émissions par événement.
//! - `assemblage` : vérifications et lint de minimisation.
//! - `destinataires` : qui prévenir (adaptateur provisoire N1, personnes en N2).
//! - `service` : `aviser`, `annuler_avis`, `etat`.
//! - `consommateur` : `notifications.avis`.
//! - `expedition` : planificateur et remise des avis échus (ENT, ancien moteur, personnes sans compte).
//! - `gabarits`, `traductions`, `sms` (N4) : rendu par langue et FALC, textes traduits, normalisation GSM et segments.
//! - `courriel` (N6, pur) : e-mail accessible, désabonnement en un clic.
//! - `liens` : liens nominatifs (jeton haché, expirant, à ouvertures limitées).
//! - `preuves` : états ouvert / lu / accusé, « lu partout », escalade, corrections, « pourquoi » et « ce que j'ai reçu » (lot N8).

pub mod acces;
pub mod assemblage;
pub mod catalogue;
pub mod consommateur;
pub mod contrat;
pub mod courriel;
pub mod desabonnement;
pub mod destinataires;
pub mod diffusion;
pub mod diffusion_db;
pub mod expedition;
pub mod gabarits;
pub mod liens;
pub mod preuves;
pub mod personnels;
pub mod pilotage;
pub mod reglages;
pub mod reglages_nature;
pub mod temps;
pub mod retours;
pub mod service;
pub mod sms;
pub mod sms_garde;
pub mod traductions;
pub mod urgence;
pub mod urgence_db;
