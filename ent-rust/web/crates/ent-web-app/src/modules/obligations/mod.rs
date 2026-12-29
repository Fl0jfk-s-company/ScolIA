//! Obligations légales : contrôle d'honorabilité des adultes (`/web/honorabilite`) et listes des élèves aux mairies
//! (`/web/listes-mairie`). Routes `/obligations…` ; droits et exclusions décidés par le serveur.

mod honorabilite;
mod mairie;
pub mod modele;

pub use honorabilite::PageHonorabilite;
pub use mairie::PageListesMairie;

pub const ADRESSE_HONORABILITE: &str = "/web/honorabilite";
pub const ADRESSE_LISTES_MAIRIE: &str = "/web/listes-mairie";
