//! Bourses (socle 26) : espace famille `/web/mes-bourses` (lot B1). Lecture seule : statut, échelon, montant annuel et trois
//! versements trimestriels, motif codé d'un refus. Personnel : `/web/bourses` (`bourses.gerer`, entrée de menu selon le moteur de droits). Atteint depuis la page « Factures » (pas d'entrée de menu propre).
//! Le serveur décide qui voit quoi ; l'écran affiche.

mod aides;
mod bareme;
mod famille;
mod fonds;
mod ma_commission;
pub mod modele;
mod personnel;
mod pieces;
mod versements;

pub use aides::{PageAidesLocales, ADRESSE_AIDES};
pub use famille::{PageBoursesFamille, ADRESSE_MES_BOURSES};
pub use fonds::{PageFondsSocial, ADRESSE_FONDS};
pub use ma_commission::{PageMaCommission, ADRESSE_MA_COMMISSION};
pub use personnel::{PageBoursesPersonnel, ADRESSE_BOURSES};
pub use versements::{PageVersementsBourses, ADRESSE_VERSEMENTS};
