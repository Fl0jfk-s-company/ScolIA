//! Arrêts et congés payés de la paie (socle 49, lots RH13a et RH13b) à `/web/paie/conges-arrets` : relevés d'IJSS, simulation du
//! maintien légal, indemnité de congés payés (maintien ou dixième) et provision. Le serveur reste l'autorité (droits, valeurs validées).

pub mod modele;

mod page;

pub use page::PageCongesArrets;
