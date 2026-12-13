//! Variables de paie du mois (socle 49, lots RH-W1 à RH-W3 : temps et variables) : la gestion à `/web/paie/variables`
//! (période, collecte, variables, décisions de la direction, contestations, contrôles, arrêté) et le salarié à
//! `/web/rh/mes-variables` (mes variables du mois, contestation). Le serveur reste l'autorité : droits, jamais pour sa propre
//! paie, gel d'une période arrêtée. Aucune rémunération n'est affichée ici : seulement les éléments variables.

pub mod modele;

mod calcul;
mod gestion;
mod moi;
mod temps;

pub use gestion::PageVariablesPaie;
pub use moi::PageMesVariables;
pub use temps::PageTempsRh;
