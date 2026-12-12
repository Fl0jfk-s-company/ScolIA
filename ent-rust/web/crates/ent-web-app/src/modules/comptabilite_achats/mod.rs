//! Achats de la comptabilité (socle 48, lots CG5 à CG7a) : fournisseurs, demandes d'achat, commandes et réceptions, factures
//! fournisseurs et lots de paiement SEPA.
//!
//! Routes : `/web/comptabilite/fournisseurs`, `/web/comptabilite/achats`, `/web/comptabilite/factures-fournisseurs`,
//! `/web/comptabilite/paiements-fournisseurs`. **L'écran n'ajoute aucune règle** : droits (`fournisseurs.*`, `achats.*`,
//! `factures_fournisseurs.*`, `paiements_fournisseurs.*`), séparation des tâches (personne ne valide sa propre demande, le
//! second valideur d'un IBAN ou d'un lot n'est pas le préparateur), seuils, rapprochement et double validation sont ceux du
//! serveur. Montants en centimes ; **aucun IBAN complet** : seuls des masques sont affichés.

mod achats;
mod commun;
mod factures;
mod fournisseurs;
mod lots;
mod modele;

pub use achats::PageAchats;
pub use commun::{a_un, message_section, ActionMotif, EditeurLignes, Lignes};
pub use factures::PageFacturesFournisseurs;
pub use fournisseurs::PageFournisseurs;
pub use lots::PagePaiementsFournisseurs;
pub use modele::composer_facture_piece;
