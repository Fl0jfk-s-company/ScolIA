//! TLS sortant post-quantique (docs/SECURITE_POST_QUANTIQUE.md).
//!
//! Tous les clients TLS de l'ENT (reqwest, ureq, lettre) sont compilés « sans
//! fournisseur » et utilisent le fournisseur par défaut de rustls installé ici :
//! aws-lc-rs, avec l'échange de clés hybride X25519MLKEM768 proposé en premier
//! (repli automatique sur X25519 si le serveur distant ne le supporte pas).

use rustls::crypto::{aws_lc_rs, CryptoProvider};
use rustls::NamedGroup;

/// Installe le fournisseur post-quantique comme défaut du processus.
/// Idempotent : sans effet si un fournisseur est déjà installé.
/// À appeler au tout début de `main`, avant toute connexion sortante.
pub fn installer() {
    if CryptoProvider::get_default().is_none() {
        // Échec = un autre thread vient d'installer : sans conséquence.
        let _ = fournisseur().install_default();
    }
}

/// Le fournisseur (aws-lc-rs) dont le premier groupe est X25519MLKEM768.
pub fn fournisseur() -> CryptoProvider {
    aws_lc_rs::default_provider()
}

/// Vrai si le fournisseur propose X25519MLKEM768 en premier.
pub fn hybride_en_tete() -> bool {
    fournisseur()
        .kx_groups
        .first()
        .is_some_and(|g| g.name() == NamedGroup::X25519MLKEM768)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x25519mlkem768_est_propose_en_premier() {
        assert!(hybride_en_tete(), "le groupe hybride doit être en tête");
    }

    #[test]
    fn installation_idempotente() {
        installer();
        installer();
        assert!(CryptoProvider::get_default().is_some());
    }
}
