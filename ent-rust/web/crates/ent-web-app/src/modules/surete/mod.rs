//! **Accueil, sorties et sûreté** (socle 14) : registre des visiteurs, mise en sûreté, sorties au portail.

mod acces;
mod alerte;
mod courrier;
mod eleve;
mod exercices;
mod main_courante;
pub mod modele;
mod portail;
mod recherche;
mod registre;
mod visiteurs;

pub use exercices::PageExercicesSurete;
pub use alerte::{PageSignalerDanger, PageSurete};
pub use ppms::PagePpms;
mod ppms;
pub use main_courante::PageMainCourante;
pub use portail::PagePortail;
pub use recherche::PageRecherche;
pub use registre::PageRegistreSecurite;
pub use visiteurs::PageVisiteurs;
