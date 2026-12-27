//! Suivi de la messagerie (socle 16) : messages des familles non traités (`/web/messages/non-traites`),
//! plage calme (`/web/parametres/messagerie`) et liens à vérifier après une interdiction de
//! communication (`/web/messages/liens-a-verifier`).
//!
//! Routes d'`ent-api` : `GET /messages/non-traites`, `GET` et `PUT /messagerie/reglage`,
//! `GET /messagerie/liens-a-verifier`, `POST /messagerie/liens/{id}/verification`. **Le serveur décide de
//! tout** (qui voit la file, qui règle la plage, qui tranche) : l'écran affiche, prépare la saisie et
//! rapporte le message du serveur en cas de refus. Aucun nom de parent ni adresse n'est affiché pour un
//! lien à vérifier : seul l'élève concerné est nommé.

mod liens;
mod matrice;
pub mod modele;
mod non_traites;
mod plage_calme;

pub use liens::PageLiensAVerifier;
pub use non_traites::PageNonTraites;
pub use plage_calme::PagePlageCalme;
