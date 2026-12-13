//! Logique pure de l'écran de l'assistant (testée sans navigateur).

use ent_web_api::ia_types::TEXTE_IA_MAX;

pub const TACHE_REFORMULER: &str = "texte.reformuler";

/// Libellé lisible d'une tâche ; un code inconnu s'affiche tel quel (jamais d'erreur d'écran).
pub fn libelle_tache(code: &str) -> String {
    match code {
        "texte.reformuler" => "Reformuler un texte".to_string(),
        "message.preparer" => "Préparer un message".to_string(),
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

/// Longueur maximale d'un message de conversation (le serveur recontrôle).
pub const MESSAGE_IA_MAX: usize = 4000;

/// Tons de réponse proposés (liste fermée, identique à la base).
pub const TONS: [&str; 3] = ["neutre", "court", "detaille"];

pub fn libelle_ton(code: &str) -> String {
    match code {
        "neutre" => "Neutre".to_string(),
        "court" => "Court".to_string(),
        "detaille" => "Détaillé".to_string(),
        autre => autre.to_string(),
    }
}

/// Auteur lisible d'un message de conversation.
pub fn auteur_lisible(code: &str) -> &'static str {
    if code == "assistant" {
        "Assistant (généré automatiquement)"
    } else {
        "Vous"
    }
}

/// Titre d'une conversation, avec un titre par défaut quand il est vide.
pub fn titre_affiche(titre: &str) -> String {
    let t = titre.trim();
    if t.is_empty() {
        "Conversation sans titre".to_string()
    } else {
        t.to_string()
    }
}

/// Message recevable avant envoi : non vide, borné.
pub fn message_recevable(texte: &str) -> Result<(), &'static str> {
    let t = texte.trim();
    if t.is_empty() {
        return Err("Saisissez votre message.");
    }
    if t.chars().count() > MESSAGE_IA_MAX {
        return Err("Le message est trop long : 4 000 caractères au plus.");
    }
    Ok(())
}

/// Libellé d'un état de brouillon.
pub fn etat_brouillon_lisible(etat: &str) -> String {
    match etat {
        "propose" => "À confirmer",
        "confirme" => "En cours",
        "execute" => "Effectué",
        "abandonne" => "Abandonné",
        "expire" => "Expiré",
        "refuse_reverification" => "Refusé : l'état a changé",
        "echec" => "Échec",
        autre => autre,
    }
    .to_string()
}

/// Seul un brouillon « à confirmer » peut être confirmé, modifié ou abandonné.
pub fn peut_confirmer(etat: &str) -> bool {
    etat == "propose"
}

/// Montant en euros, virgule décimale (« 50,00 € »).
pub fn euros(centimes: u32) -> String {
    format!("{},{:02} €", centimes / 100, centimes % 100)
}

/// Motifs d'incident (liste fermée du serveur) : (code, libellé).
pub const MOTIFS_INCIDENT: &[(&str, &str)] = &[
    ("fuite_donnees", "Fuite de données"),
    ("contenu_illicite", "Contenu illicite"),
    ("signalement_personne", "Signalement d'une personne"),
    ("enquete_interne", "Enquête interne"),
    ("autre", "Autre motif"),
];

pub fn motif_incident_lisible(code: &str) -> String {
    MOTIFS_INCIDENT
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| l.to_string())
}

pub fn etat_incident_lisible(etat: &str) -> String {
    match etat {
        "ouvert" => "En attente de validation".to_string(),
        "valide" => "Validé : accès ouvert".to_string(),
        "refuse" => "Refusé".to_string(),
        "clos" => "Clos".to_string(),
        autre => autre.to_string(),
    }
}

/// Une autre personne peut valider ou refuser tant que l'incident est ouvert (le serveur refuse l'ouvreur et l'auteur).
pub fn peut_decider_incident(etat: &str) -> bool {
    etat == "ouvert"
}

pub fn peut_lire_incident(etat: &str) -> bool {
    etat == "valide"
}

pub fn peut_clore_incident(etat: &str) -> bool {
    matches!(etat, "ouvert" | "valide")
}

/// Consigne recevable avant envoi : non vide, pas plus de [`TEXTE_IA_MAX`] caractères (le serveur recontrôle).
pub fn consigne_recevable(consigne: &str) -> Result<(), &'static str> {
    let t = consigne.trim();
    if t.is_empty() {
        return Err("Dites à l'assistant ce que le message doit contenir.");
    }
    if t.chars().count() > TEXTE_IA_MAX {
        return Err("La consigne est trop longue : 4 000 caractères au plus.");
    }
    Ok(())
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
    fn incidents_libelles_et_actions() {
        assert_eq!(motif_incident_lisible("fuite_donnees"), "Fuite de données");
        assert_eq!(motif_incident_lisible("inconnu"), "inconnu");
        assert!(peut_decider_incident("ouvert") && !peut_decider_incident("valide"));
        assert!(
            peut_lire_incident("valide")
                && !peut_lire_incident("ouvert")
                && !peut_lire_incident("clos")
        );
        assert!(
            peut_clore_incident("ouvert")
                && peut_clore_incident("valide")
                && !peut_clore_incident("clos")
        );
        assert!(etat_incident_lisible("valide").contains("accès"));
    }

    #[test]
    fn consigne_vide_ou_trop_longue_refusee() {
        assert!(consigne_recevable("  ").is_err());
        assert!(consigne_recevable("Prévenir de la sortie de jeudi").is_ok());
        assert!(consigne_recevable(&"a".repeat(TEXTE_IA_MAX + 1)).is_err());
    }

    #[test]
    fn conversation_libelles_et_messages() {
        assert_eq!(titre_affiche("  "), "Conversation sans titre");
        assert_eq!(titre_affiche("Mon sujet"), "Mon sujet");
        assert_eq!(auteur_lisible("personne"), "Vous");
        assert!(auteur_lisible("assistant").contains("automatiquement"));
        assert!(message_recevable("").is_err());
        assert!(message_recevable("Bonjour").is_ok());
        assert!(message_recevable(&"a".repeat(MESSAGE_IA_MAX + 1)).is_err());
        assert_eq!(libelle_ton("detaille"), "Détaillé");
    }

    #[test]
    fn etats_de_brouillon() {
        assert!(peut_confirmer("propose"));
        for e in [
            "confirme",
            "execute",
            "abandonne",
            "expire",
            "refuse_reverification",
            "echec",
        ] {
            assert!(!peut_confirmer(e));
        }
        assert_eq!(etat_brouillon_lisible("propose"), "À confirmer");
        assert_eq!(etat_brouillon_lisible("autre_chose"), "autre_chose");
    }

    #[test]
    fn libelles_et_euros() {
        assert_eq!(libelle_tache("texte.reformuler"), "Reformuler un texte");
        assert_eq!(libelle_tache("inconnue.x"), "inconnue.x");
        assert_eq!(euros(5000), "50,00 €");
        assert_eq!(euros(1205), "12,05 €");
    }
}
