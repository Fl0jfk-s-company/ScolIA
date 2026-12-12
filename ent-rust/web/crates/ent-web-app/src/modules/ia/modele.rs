//! Logique pure de l'écran de l'assistant (testée sans navigateur).

use ent_web_api::ia_types::TEXTE_IA_MAX;

pub const TACHE_REFORMULER: &str = "texte.reformuler";

/// Libellé lisible d'une tâche ; un code inconnu s'affiche tel quel (jamais d'erreur d'écran).
pub fn libelle_tache(code: &str) -> String {
    match code {
        "texte.reformuler" => "Reformuler un texte".to_string(),
        "assistant.etat" => "État de l'assistant".to_string(),
        "assistant.journal" => "Résumé du journal de l'assistant".to_string(),
        autre => autre.to_string(),
    }
}

/// Texte recevable avant envoi : non vide, pas plus de [`TEXTE_IA_MAX`] caractères (le serveur recontrôle).
pub fn reformulation_recevable(texte: &str) -> Result<(), &'static str> {
    let t = texte.trim();
    if t.is_empty() {
        return Err("Saisissez le texte à reformuler.");
    }
    if t.chars().count() > TEXTE_IA_MAX {
        return Err("Le texte est trop long : 4 000 caractères au plus.");
    }
    Ok(())
}

/// Montant en euros, virgule décimale (« 50,00 € »).
pub fn euros(centimes: u32) -> String {
    format!("{},{:02} €", centimes / 100, centimes % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texte_vide_ou_trop_long_refuse() {
        assert!(reformulation_recevable("   ").is_err());
        assert!(reformulation_recevable("Bonjour").is_ok());
        assert!(reformulation_recevable(&"a".repeat(TEXTE_IA_MAX)).is_ok());
        assert!(reformulation_recevable(&"a".repeat(TEXTE_IA_MAX + 1)).is_err());
    }

    #[test]
    fn libelles_et_euros() {
        assert_eq!(libelle_tache("texte.reformuler"), "Reformuler un texte");
        assert_eq!(libelle_tache("inconnue.x"), "inconnue.x");
        assert_eq!(euros(5000), "50,00 €");
        assert_eq!(euros(1205), "12,05 €");
    }
}
