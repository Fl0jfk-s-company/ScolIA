//! Logique d'écran pure des documents de l'assistant (sans Leptos ni réseau, testée en natif). Aucune règle de portée : le serveur filtre
//! (validée, non retirée, public de la personne) dans la requête et juge chaque droit.

pub const TITRE_MAX: usize = 200;
pub const TEXTE_MAX: usize = 20_000;
pub const QUESTION_MAX: usize = 500;

/// Publics proposables : (code envoyé au serveur, libellé).
pub const PUBLICS_DOCUMENT: &[(&str, &str)] = &[
    ("personnels", "Personnels"),
    ("familles", "Familles"),
    ("eleves", "Élèves"),
    ("tous", "Tout le monde"),
];

pub fn public_document_lisible(code: &str) -> String {
    PUBLICS_DOCUMENT
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

pub fn etat_document_lisible(etat: &str) -> String {
    match etat {
        "a_valider" => "À valider".to_string(),
        "validee" => "Publiée".to_string(),
        "retiree" => "Retirée".to_string(),
        autre => autre.to_string(),
    }
}

/// La validation revient à une autre personne que l'auteur ; le serveur le refuse si c'est la même.
pub fn peut_valider_document(etat: &str) -> bool {
    etat == "a_valider"
}

pub fn peut_retirer_document(etat: &str) -> bool {
    matches!(etat, "a_valider" | "validee")
}

pub fn question_documents_recevable(q: &str) -> Result<(), &'static str> {
    let n = q.trim().chars().count();
    if n == 0 {
        Err("Écrivez votre question.")
    } else if n > QUESTION_MAX {
        Err("La question est trop longue (500 caractères au plus).")
    } else {
        Ok(())
    }
}

pub fn entree_document_recevable(titre: &str, texte: &str) -> Result<(), &'static str> {
    if titre.trim().is_empty() {
        Err("Donnez un titre.")
    } else if titre.trim().chars().count() > TITRE_MAX {
        Err("Le titre est trop long (200 caractères au plus).")
    } else if texte.trim().is_empty() {
        Err("Le texte est vide.")
    } else if texte.trim().chars().count() > TEXTE_MAX {
        Err("Le texte est trop long (20 000 caractères au plus).")
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_etats() {
        assert_eq!(public_document_lisible("tous"), "Tout le monde");
        assert_eq!(public_document_lisible("autre"), "autre");
        assert_eq!(etat_document_lisible("validee"), "Publiée");
        assert!(peut_valider_document("a_valider") && !peut_valider_document("validee"));
        assert!(peut_retirer_document("validee") && !peut_retirer_document("retiree"));
    }

    #[test]
    fn question_et_entree_recevables() {
        assert!(question_documents_recevable("  ").is_err());
        assert!(question_documents_recevable("Horaires ?").is_ok());
        assert!(question_documents_recevable(&"a".repeat(QUESTION_MAX + 1)).is_err());
        assert!(entree_document_recevable("", "x").is_err());
        assert!(entree_document_recevable("T", "  ").is_err());
        assert!(entree_document_recevable("T", &"a".repeat(TEXTE_MAX + 1)).is_err());
        assert!(entree_document_recevable("T", "x").is_ok());
    }
}
