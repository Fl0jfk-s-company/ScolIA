//! Clé d'idempotence d'un formulaire qui encaisse : tirée au hasard au premier envoi, gardée tant que l'envoi n'a pas réussi
//! (double clic, nouvel essai après une coupure), renouvelée après un succès. Deux ouvertures du même écran n'ont **jamais** la
//! même clé : une clé faite d'un simple compteur repartirait de zéro et le serveur prendrait le règlement suivant pour un renvoi.

use leptos::prelude::*;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub struct CleEnvoi(RwSignal<Option<Uuid>>);

impl CleEnvoi {
    pub fn nouvelle() -> Self {
        Self(RwSignal::new(None))
    }

    /// La clé de l'envoi en cours. `None` si le navigateur ne donne pas de hasard : mieux vaut aucune clé qu'une clé répétée.
    pub fn courante(&self) -> Option<Uuid> {
        if self.0.get_untracked().is_none() {
            self.0.set(tirer());
        }
        self.0.get_untracked()
    }

    /// L'envoi a réussi : le suivant est un autre règlement.
    pub fn renouveler(&self) {
        self.0.set(None);
    }
}

/// 16 octets du générateur du navigateur, en UUID version 4.
#[cfg(target_arch = "wasm32")]
fn tirer() -> Option<Uuid> {
    let mut o = [0u8; 16];
    web_sys::window()?
        .crypto()
        .ok()?
        .get_random_values_with_u8_array(&mut o)
        .ok()?;
    Some(uuid::Builder::from_random_bytes(o).into_uuid())
}

/// Hors navigateur (rendu serveur, tests) : graine aléatoire du système par la bibliothèque standard.
#[cfg(not(target_arch = "wasm32"))]
fn tirer() -> Option<Uuid> {
    use std::hash::{BuildHasher, RandomState};
    let moitie = || RandomState::new().hash_one(0u8);
    let o = (u128::from(moitie()) << 64) | u128::from(moitie());
    Some(uuid::Builder::from_random_bytes(o.to_be_bytes()).into_uuid())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deux_ouvertures_deux_cles_et_la_meme_jusqu_au_succes() {
        let proprietaire = Owner::new();
        proprietaire.set();
        let (a, b) = (CleEnvoi::nouvelle(), CleEnvoi::nouvelle());
        let premiere = a.courante().expect("clé");
        assert_eq!(a.courante(), Some(premiere), "un nouvel essai garde sa clé");
        assert_ne!(
            b.courante(),
            Some(premiere),
            "un autre écran a une autre clé"
        );
        a.renouveler();
        assert_ne!(a.courante(), Some(premiere), "après un succès, autre clé");
    }
}
