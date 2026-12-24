//! Comptabilité, régie d'avances (socle 48, lot CG4b suite) : `/web/comptabilite/regie`. Le régisseur désigné saisit ses petites
//! dépenses et photographie le justificatif dans le délai de la régie (48 h par défaut) ; le comptable crée la régie, consent et
//! reconstitue l'avance, valide (compte de charge) ou refuse les dépenses, relance les retards et clôture. L'écran n'ajoute aucune
//! règle : droits `regie.gerer` et `regie.depenser`, plafonds, espèces attendues et séparation des tâches sont ceux du serveur.
//! Aucun nom d'élève ni de famille (R-CG21).

pub(crate) mod modele;
mod page;
mod photo;

pub use page::PageRegie;
