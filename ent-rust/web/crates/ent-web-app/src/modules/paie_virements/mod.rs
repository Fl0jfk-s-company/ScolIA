//! Paie, RH19d : `/web/paie/virements` (IBAN à valider, virement des nets) et `/web/paie/taux` (taux nationaux).
//! Le serveur reste l'autorité (droits, double regard) : l'écran n'affiche que ce qu'il permet.

pub mod modele;
mod taux;
mod virements;

pub use taux::PageTauxPaie;
pub use virements::PageVirementsPaie;
