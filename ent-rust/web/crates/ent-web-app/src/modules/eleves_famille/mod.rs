//! « Informations de mon enfant » (socle 2, E9f) : la famille (ou l'élève majeur) signale une information
//! de la fiche à corriger et suit sa demande. **Une demande n'est jamais une modification** : le
//! secrétariat décide. La valeur actuelle de la fiche n'est jamais montrée ici.
//!
//! Routes d'`ent-api` : `GET /famille/enfants`, `GET /eleves/{id}/propositions/champs`,
//! `GET` et `POST /eleves/{id}/propositions`, `POST /eleves/propositions/{id}/retrait`. Le serveur juge le
//! lien, la majorité et les champs ouverts ; les champs qui exigent une pièce ne sont pas proposés ici
//! (le dépôt de pièce n'est pas encore branché) : l'écran renvoie au secrétariat.

pub mod modele;
mod page;

pub use page::PageInformationsEnfant;
