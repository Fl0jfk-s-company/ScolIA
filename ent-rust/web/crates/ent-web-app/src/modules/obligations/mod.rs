//! Obligations légales : contrôle d'honorabilité des adultes (`/web/honorabilite`) et listes des élèves aux mairies
//! (`/web/listes-mairie`), registre d'accessibilité, professions des responsables et constat d'effectifs. Routes `/obligations…` ; droits et exclusions décidés par le serveur.

mod accessibilite;
mod effectifs;
mod honorabilite;
mod mairie;
pub mod modele;
mod professions;

pub use accessibilite::PageAccessibilite;
pub use effectifs::PageConstatEffectifs;
pub use honorabilite::PageHonorabilite;
pub use mairie::PageListesMairie;
pub use professions::PageProfessions;

pub const ADRESSE_HONORABILITE: &str = "/web/honorabilite";
pub const ADRESSE_LISTES_MAIRIE: &str = "/web/listes-mairie";
pub const ADRESSE_ACCESSIBILITE: &str = "/web/registre-accessibilite";
pub const ADRESSE_PROFESSIONS: &str = "/web/professions-responsables";
pub const ADRESSE_CONSTAT_EFFECTIFS: &str = "/web/constat-effectifs";
