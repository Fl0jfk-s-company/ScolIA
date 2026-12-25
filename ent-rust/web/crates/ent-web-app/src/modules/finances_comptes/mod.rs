//! Comptes payeurs (socle 24, lots F1 et F2) : guichet financier et payeurs d'un élève.
//!
//! Écrans :
//! - `/web/guichet` (`guichet.rs`, `facturation.guichet`) : recherche du payeur présent (nom et prénom complets,
//!   preuve d'identité), un compte à la fois ;
//! - `/web/payeurs` (`payeurs.rs`, `facturation.lire` ou `facturation.engagements`) : répartition en vigueur,
//!   proposition d'une nouvelle répartition, décision sur les conséquences (avoirs proposés, reste dû).
//!
//! - `/web/comptes-debiteurs` (`debiteurs.rs`, `facturation.lire` ou `facturation.engagements`) : comptes (filtres,
//!   nouvel organisme), prises en charge d'organismes (création, réactivation, alertes), tâches financières.
//! - `/web/repartition-payeurs` (`famille.rs`, familles) : accepter ou refuser un changement de payeur proposé.
//! - `/web/journal-financier` (`journal.rs`) : journal en ajout seul et réglage du quota du guichet.
//!
//! Routes d'`ent-api` : `/finances/guichet/*`, `/finances/comptes`, `/finances/eleves/{id}/payeurs|designations`,
//! `/finances/consequences*`. Le serveur décide de tout ; l'écran affiche et relaie. L'espace famille (mes comptes,
//! acceptation d'une désignation, demande de répartition) et les prises en charge d'organismes viennent après.

mod comptes_payeurs;
mod debiteurs;
mod famille;
mod guichet;
mod journal;
pub mod modele;
mod payeurs;
mod qui_paie;

pub use comptes_payeurs::{ComptesPayeurs, FoyersPayeurs, SelectionFoyer};
pub use debiteurs::{PageComptesDebiteurs, ADRESSE_DEBITEURS};
pub use famille::{PageRepartitionFamille, ADRESSE_REPARTITION};
pub use guichet::{PageGuichet, ADRESSE_GUICHET};
pub use journal::{PageJournalFinancier, ADRESSE_JOURNAL};
pub use payeurs::{PagePayeurs, ADRESSE_PAYEURS};
