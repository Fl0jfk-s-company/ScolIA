//! « Mes coordonnées » (socle 4, lot A2, `/web/mes-coordonnees`) : la personne connectée (responsable
//! légal, élève majeur, personnel) voit ses coordonnées en vigueur, en ajoute, remplace une valeur, règle
//! leurs usages, en retire, et lit l'historique (qui a changé quoi, jamais les valeurs).
//!
//! Routes d'`ent-api` : `GET` et `POST /dossier/moi/coordonnees`, `PUT …/{id}`, `POST …/{id}/retirer`,
//! `POST …/{id}/usages`, `GET …/historique`. **Le serveur décide de tout** (normalisation, doublons,
//! preuve de possession) ; la vérification par code n'est pas encore branchée dans cet écran : une
//! coordonnée « déclarée » est dite telle.

pub mod modele;
mod page;

pub use page::PageMesCoordonnees;
