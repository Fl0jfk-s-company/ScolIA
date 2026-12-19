//! Écrans « Qualité des fiches » du socle 2 (lots E9d et E9e) : la file des propositions de
//! modification des fiches (`/web/fiches/propositions`) et les doublons probables (`/web/fiches/doublons`).
//!
//! Routes d'`ent-api` : `GET /eleves/propositions`, `POST /eleves/propositions/{id}/decision`,
//! `GET /eleves/doublons`, `POST /eleves/doublons/detecter`, `POST /eleves/doublons/non-doublon`.
//! **Le serveur décide de tout** (droit, périmètre, fiche modifiée depuis le dépôt, champ verrouillé) ;
//! l'écran présente, prépare la décision et affiche le message du serveur en cas de refus.

mod doublons;
pub mod modele;
mod propositions;

pub use doublons::PageDoublonsEleves;
pub use propositions::PagePropositionsEleves;
