//! Pilotage (socle 47, lots PI1 à PI4) : `/web/pilotage`. Indicateurs agrégés de l'établissement (effectifs, structure, assiduité) par
//! période, avec la comparaison à l'an dernier et le tableau de bord du profil. L'écran n'ajoute aucune règle : droits `pilotage.lire` et
//! `pilotage.parametrer`, seuils de secret statistique, masquage et cloisonnement sont ceux du serveur. Une cellule masquée n'affiche
//! jamais un nombre, ni un zéro. Aucun nom d'élève ni de personnel.

mod activite_personnels;
mod concordance;
mod contexte;
mod documents;
pub(crate) mod modele;
mod page;
mod publication;
mod reglages;
mod suivi;

pub use page::PagePilotage;
pub use publication::{PageEtablissementEnChiffres, PageMonActivite};
