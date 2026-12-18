//! Comptabilité, factures fournisseurs et paiements (socle 48, écrans CG-W3 et CG-W4) : `/web/comptabilite/factures` (dépôt,
//! rapprochement à trois voies, blocages, litiges, bon à payer) et `/web/comptabilite/paiements` (factures à payer, lots de
//! virement à double validation, fichier SEPA, remise). L'écran n'ajoute aucune règle : droits `factures_fournisseurs.*` et
//! `paiements_fournisseurs.*`, séparation des tâches, seuils, carence d'IBAN et état « payé » sont ceux du serveur. Un lot dont le
//! fichier est généré n'est jamais présenté comme payé. **Aucun IBAN complet affiché**, aucun nom d'élève ni de famille (R-CG21).

mod factures;
pub(crate) mod modele;
mod paiements;

pub use factures::PageFactures;
pub use paiements::PagePaiements;
