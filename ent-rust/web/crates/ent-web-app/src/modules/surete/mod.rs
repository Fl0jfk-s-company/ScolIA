//! **Accueil, sorties et sûreté** (socle 14) : registre des visiteurs, mise en sûreté, sorties au portail.

mod alerte;
mod eleve;
pub mod modele;
mod portail;
mod visiteurs;

pub use alerte::PageSurete;
pub use portail::PagePortail;
pub use visiteurs::PageVisiteurs;
