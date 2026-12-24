//! Le catalogue des textes. Un document = un texte, ses champs, ses tableaux.

use crate::{Champ, Modele, TableModele};

mod assiduite;
mod conseils;
mod discipline;
mod inscription;
mod listes;
mod personnel;
mod scolarite;
mod stages;

/// Champ sans lequel le document n'est pas produit.
const fn req(cle: &'static str, libelle: &'static str) -> Champ {
    Champ {
        cle,
        libelle,
        requis: true,
    }
}

/// Champ facultatif : la phrase ou la ligne qui le cite disparaît s'il est vide.
const fn opt(cle: &'static str, libelle: &'static str) -> Champ {
    Champ {
        cle,
        libelle,
        requis: false,
    }
}

const fn tab(cle: &'static str, colonnes: &'static [&'static str]) -> TableModele {
    TableModele { cle, colonnes }
}

/// Tous les documents, groupés par domaine.
pub static MODELES: [&[Modele]; 8] = [
    assiduite::MODELES,
    discipline::MODELES,
    conseils::MODELES,
    stages::MODELES,
    personnel::MODELES,
    listes::MODELES,
    scolarite::MODELES,
    inscription::MODELES,
];

/// Le document de ce code.
pub fn modele(code: &str) -> Option<&'static Modele> {
    MODELES
        .iter()
        .flat_map(|g| g.iter())
        .find(|m| m.code == code)
}
