//! Logique pure des écrans de mot de passe (aucun Leptos, aucun réseau).

use ent_web_api::ApiError;

/// Longueur minimale imposée par le serveur (`ent-auth`) ; il reste juge.
pub const LONGUEUR_MIN: usize = 10;

/// Mot de passe figurant parmi les plus devinables (le serveur en est juge).
const MESSAGE_TROP_FACILE: &str =
    "Ce mot de passe est trop facile à deviner. Choisissez plutôt quelques mots sans rapport entre eux.";

/// Réponse affichée après toute demande : elle ne dit jamais si le compte existe.
pub const MESSAGE_DEMANDE_NEUTRE: &str =
    "Si un compte existe pour cette adresse, un e-mail vient de partir avec un lien pour choisir un nouveau mot de passe. Le lien est valable 30 minutes : pensez à regarder les courriers indésirables.";

/// Adresse saisie, débarrassée des espaces, ou message à afficher.
pub fn valider_email(saisie: &str) -> Result<String, &'static str> {
    let a = saisie.trim();
    let correcte = a
        .split_once('@')
        .is_some_and(|(avant, apres)| !avant.is_empty() && apres.contains('.'))
        && !a.contains(char::is_whitespace)
        && a.len() <= 254;
    if correcte {
        Ok(a.to_string())
    } else {
        Err("Indiquez une adresse e-mail complète, par exemple prenom.nom@exemple.fr.")
    }
}

/// Contrôle local d'un nouveau mot de passe et de sa confirmation.
pub fn valider_nouveau(mdp: &str, confirmation: &str) -> Result<(), &'static str> {
    if mdp.chars().count() < LONGUEUR_MIN {
        return Err("Le mot de passe doit compter au moins 10 caractères.");
    }
    if mdp != confirmation {
        return Err("Les deux mots de passe ne sont pas identiques.");
    }
    Ok(())
}

/// Jeton lu dans l'adresse : chaîne hexadécimale ou base64url courte, sinon le lien est refusé sans appel.
pub fn jeton_valide(brut: Option<&str>) -> Option<String> {
    let j = brut?.trim();
    let correct = (16..=256).contains(&j.len())
        && j.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.');
    correct.then(|| j.to_string())
}

/// Message après un refus du serveur sur le choix du mot de passe.
pub fn message_refus(e: &ApiError) -> String {
    match e {
        ApiError::Invalide(m) if m.contains("trop court") => {
            "Ce mot de passe est trop court : 10 caractères au moins.".into()
        }
        ApiError::Invalide(m) if m.contains("trop facile") => MESSAGE_TROP_FACILE.into(),
        ApiError::Invalide(m) if m.contains("trop long") => "Ce mot de passe est trop long.".into(),
        ApiError::Invalide(_) | ApiError::NonConnecte | ApiError::Introuvable(_) => {
            "Ce lien n'est plus valable : il a déjà servi ou il a expiré. Demandez-en un nouveau."
                .into()
        }
        autre => autre.message_utilisateur(),
    }
}

/// Message après un refus du changement de mot de passe depuis le compte.
pub fn message_refus_changement(e: &ApiError) -> String {
    match e {
        ApiError::Invalide(m) if m.contains("trop court") => {
            "Ce mot de passe est trop court : 10 caractères au moins.".into()
        }
        ApiError::Invalide(m) if m.contains("trop facile") => MESSAGE_TROP_FACILE.into(),
        ApiError::Interdit(_) => "Le mot de passe actuel n'est pas le bon.".into(),
        autre => autre.message_utilisateur(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_adresse_incomplete_est_refusee() {
        assert_eq!(
            valider_email("  a.b@exemple.fr "),
            Ok("a.b@exemple.fr".into())
        );
        for mauvaise in ["", "a", "a@b", "@exemple.fr", "a b@exemple.fr"] {
            assert!(valider_email(mauvaise).is_err(), "{mauvaise}");
        }
    }

    #[test]
    fn le_nouveau_mot_de_passe_a_dix_caracteres_et_se_confirme() {
        assert!(valider_nouveau("neuf-lettr", "neuf-lettr").is_ok());
        assert!(valider_nouveau("court", "court").is_err());
        assert!(valider_nouveau("assez-long-1", "assez-long-2").is_err());
        // Compté en caractères, pas en octets.
        assert!(valider_nouveau("ééééééééé", "ééééééééé").is_err());
    }

    #[test]
    fn un_jeton_suspect_n_est_pas_envoye() {
        assert!(jeton_valide(None).is_none());
        assert!(jeton_valide(Some("abc")).is_none());
        assert!(jeton_valide(Some("<script>alert(1)</script>")).is_none());
        assert_eq!(
            jeton_valide(Some(" 0123456789abcdef0123 ")),
            Some("0123456789abcdef0123".into())
        );
    }

    #[test]
    fn un_lien_perime_se_dit_clairement() {
        let e = ApiError::Invalide("lien de réinitialisation invalide ou expiré".into());
        assert!(message_refus(&e).contains("n'est plus valable"));
        let c = ApiError::Invalide("mot de passe trop court".into());
        assert!(message_refus(&c).contains("10 caractères"));
        let f = ApiError::Invalide("mot de passe trop facile à deviner".into());
        assert!(message_refus(&f).contains("facile à deviner"));
        assert!(message_refus_changement(&f).contains("facile à deviner"));
    }
}
