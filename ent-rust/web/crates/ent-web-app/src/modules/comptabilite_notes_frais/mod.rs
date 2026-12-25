//! Comptabilité, notes de frais (socle 48, lot CG6b) : `/web/comptabilite/notes-frais`. Un agent saisit ses dépenses (justificatif
//! par ligne) et ses trajets au barème kilométrique, soumet sa note ; le valideur, le comptable puis le règlement la suivent. L'écran
//! n'ajoute aucune règle : droits (`achats.demander`, `achats.valider`, `budget.voter`, `comptabilite.saisir`,
//! `paiements_fournisseurs.valider`), séparation des tâches, plafonds, barème et visibilité (R-CG54) sont ceux du serveur. Aucun
//! IBAN ni nom d'élève ou de famille (R-CG21).

pub(crate) mod modele;
mod page;

pub use page::PageNotesFrais;
