//! Bulletins de paie (socle 49, lots RH-W4, RH16, RH16b, RH16c) : « Mes bulletins » à `/web/rh/mes-bulletins` (liste, détail expliqué
//! ligne par ligne, PDF, qui a consulté mes bulletins) et la consultation individuelle par la direction à `/web/paie/bulletins`
//! (salarié, mois, **motif obligatoire**, jamais en masse). Le serveur reste l'autorité : droits, motif, plafond horaire.

pub mod modele;

mod direction;
mod mes_bulletins;

pub use direction::PageBulletinsDirection;
pub use mes_bulletins::PageMesBulletins;
