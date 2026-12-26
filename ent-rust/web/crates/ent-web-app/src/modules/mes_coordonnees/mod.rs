//! « Mes coordonnées » (socle 4, lot A2, `/web/mes-coordonnees`) : la personne connectée (responsable
//! légal, élève majeur, personnel) voit ses coordonnées en vigueur, en ajoute, remplace une valeur, règle
//! leurs usages, en retire, et lit l'historique (qui a changé quoi, jamais les valeurs).
//!
//! Routes d'`ent-api` : `GET` et `POST /dossier/moi/coordonnees`, `PUT …/{id}`, `POST …/{id}/retirer`,
//! `POST …/{id}/usages`, `GET …/historique`, `POST …/{id}/verification[/confirmer]`, préférences de contact
//! et consentements (`composants_metier::contact_personne`). **Le serveur décide de tout** (normalisation,
//! doublons, preuve de possession) ; une coordonnée non vérifiée est dite « déclarée ».

pub mod modele;
mod page;

pub use page::PageMesCoordonnees;
