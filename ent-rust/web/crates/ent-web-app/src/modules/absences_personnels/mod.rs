//! Absences des personnels (socle 15, lots A11a à A11f) : déclarer et « mes absences » (agent), files de
//! traitement et fiche d'une absence (valideur, instructeur), « ce matin » avec propositions de
//! remplacement, « mes remplacements » (réponses du remplaçant), heures et états mensuels (A11d), remplacement de
//! courte durée (A11e), paramétrage (A11f), rattrapages dus (A8) et grève avec tableau de crise (A9).
//!
//! Routes d'`ent-api` : `/personnels/absences/*` (réutilisées, aucune réécriture). Le serveur décide
//! de tout : droits §23, circuit, confidentialité (un professeur ne lit jamais un motif), traitements
//! permis, chevauchements. L'écran propose ce que la personne peut tenter et affiche les refus.
//!
//! Limites assumées (voir `docs/socles/15_ABSENCES_A11_ABC.md`) : les instants des absences sont
//! affichés en heure de Paris (le DTO ne donne pas le jour de l'établissement) ; le « travail prévu »
//! (ABP-118) renvoie au cahier de textes, sans écriture ici.

pub mod modele;
pub mod modele_conservation;
pub mod modele_heures;
pub mod modele_parametrage;
pub mod modele_presences;
pub mod modele_rattrapages;
pub mod modele_rcd;
pub mod modele_suppleance;

mod ce_matin;
mod commun;
mod conservation;
mod declarer;
mod etats_heures;
mod fiche;
mod fiche_pieces;
pub(crate) mod fichiers;
mod files;
mod greves;
mod heures;
mod mes_absences;
mod paie;
mod parametrage;
mod presences;
mod rattrapages;
mod rcd;
mod rectorat;
mod remplacements;
mod signaler;
mod suppleance;

pub use ce_matin::PageCeMatin;
pub use conservation::PagePurgesAVenir;
pub use declarer::PageDeclarerAbsence;
pub use etats_heures::PageEtatsHeures;
pub use fiche::PageFicheAbsence;
pub use files::PageFilesAbsences;
pub use greves::PageGreves;
pub use heures::PageMesHeures;
pub use mes_absences::PageMesAbsences;
pub use parametrage::PageParametrageAbsences;
pub use presences::PagePresences;
pub use rattrapages::PageRattrapages;
pub use rcd::PageRcd;
pub use remplacements::PageMesRemplacements;
pub use signaler::PageSignalerAbsence;
