//! Logique d'écran de la messagerie de l'infirmerie.

use ent_web_api::EtatBoiteInfirmerie;

/// Longueur acceptée par le serveur pour le texte vérifié.
pub const MAX_TEXTE: usize = 10_000;

pub fn texte_a_verifier(texte: &str) -> Result<&str, &'static str> {
    let t = texte.trim();
    if t.is_empty() {
        Err("Écrivez d'abord le texte à vérifier.")
    } else if t.chars().count() > MAX_TEXTE {
        Err("Texte trop long.")
    } else {
        Ok(t)
    }
}

/// La boîte est à aligner : absente, ou des membres du cercle n'y sont pas.
pub fn a_aligner(e: &EtatBoiteInfirmerie) -> bool {
    e.boite_id.is_none() || !e.manquants.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn un_texte_vide_ou_trop_long_n_est_pas_envoye() {
        assert!(texte_a_verifier("  ").is_err());
        assert!(texte_a_verifier(&"a".repeat(MAX_TEXTE + 1)).is_err());
        assert_eq!(texte_a_verifier(" rendez-vous "), Ok("rendez-vous"));
    }

    #[test]
    fn sans_boite_il_faut_aligner() {
        let mut e = EtatBoiteInfirmerie {
            boite_id: None,
            boite_active: false,
            cercle: vec![],
            manquants: vec![],
            hors_cercle: vec![],
        };
        assert!(a_aligner(&e));
        e.boite_id = Some(Uuid::nil());
        assert!(!a_aligner(&e));
    }
}
