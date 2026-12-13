//! Logique pure de la page d'acceptation d'une invitation d'agent (`/invitation-personnel?token=…`).
//! Le serveur décide de tout ; l'écran n'ajoute que des contrôles de confort.

use ent_web_api::{ApiError, SaisieAcceptation};

/// Longueur du jeton émis par le serveur (96 caractères hexadécimaux minuscules).
pub const JETON_LONGUEUR: usize = 96;
pub const MOT_DE_PASSE_MIN: usize = 12;

/// Jeton lu dans l'adresse : forme exacte, sinon `None` (le lien est alors « incomplet »).
pub fn jeton_valide(brut: Option<&str>) -> Option<String> {
    let t = brut?.trim();
    (t.len() == JETON_LONGUEUR
        && t.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then(|| t.to_string())
}

/// Ce que doit faire la personne, selon l'aperçu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parcours {
    /// Identité existante : se connecter puis confirmer le rattachement.
    Rattacher,
    /// Nouvelle identité : choisir un mot de passe (adresse et nom en plus pour un QR code).
    Creer { par_qr: bool },
}

pub fn parcours(identite_existante: bool, canal: &str) -> Parcours {
    if identite_existante {
        Parcours::Rattacher
    } else {
        Parcours::Creer {
            par_qr: canal == "qr",
        }
    }
}

/// Contrôle de confort d'une création de compte ; renvoie la saisie à envoyer.
pub fn saisie_creation(
    par_qr: bool,
    mot_de_passe: &str,
    confirmation: &str,
    email: &str,
    nom: &str,
) -> Result<SaisieAcceptation, &'static str> {
    if mot_de_passe.chars().count() < MOT_DE_PASSE_MIN {
        return Err("Le mot de passe doit contenir au moins 12 caractères.");
    }
    if mot_de_passe != confirmation {
        return Err("Les deux mots de passe ne sont pas identiques.");
    }
    let mut s = SaisieAcceptation {
        mot_de_passe: Some(mot_de_passe.to_string()),
        ..Default::default()
    };
    if par_qr {
        let e = email.trim();
        let mut p = e.splitn(2, '@');
        let (l, d) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
        if l.is_empty() || !d.contains('.') || e.chars().any(char::is_whitespace) {
            return Err("Saisissez une adresse e-mail valide.");
        }
        if nom.trim().is_empty() {
            return Err("Saisissez votre nom.");
        }
        s.email = Some(e.to_string());
        s.nom_affiche = Some(nom.trim().to_string());
    }
    Ok(s)
}

/// Message d'une erreur à la consultation ou à l'acceptation. Un refus ne dit jamais pourquoi.
pub fn message_erreur(e: &ApiError) -> String {
    match e {
        ApiError::Invalide(_) | ApiError::Introuvable(_) => {
            "Cette invitation est invalide, expirée ou déjà utilisée. Demandez à votre établissement de vous en envoyer une nouvelle."
                .into()
        }
        ApiError::NonConnecte => {
            "Connectez-vous avec le compte concerné, puis rouvrez ce lien.".into()
        }
        ApiError::TropDeRequetes => "Trop de tentatives. Patientez quelques minutes.".into(),
        autre => autre.message_utilisateur(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeton_de_l_adresse() {
        let bon = "ab01".repeat(24);
        assert_eq!(jeton_valide(Some(&bon)).as_deref(), Some(bon.as_str()));
        assert_eq!(
            jeton_valide(Some(&format!(" {bon} "))).as_deref(),
            Some(bon.as_str())
        );
        assert_eq!(jeton_valide(None), None);
        assert_eq!(jeton_valide(Some(&bon[..95])), None);
        assert_eq!(jeton_valide(Some(&bon.to_uppercase())), None);
        assert_eq!(jeton_valide(Some(&"g".repeat(96))), None);
    }

    #[test]
    fn parcours_selon_l_apercu() {
        assert_eq!(parcours(true, "email"), Parcours::Rattacher);
        assert_eq!(parcours(true, "qr"), Parcours::Rattacher);
        assert_eq!(parcours(false, "email"), Parcours::Creer { par_qr: false });
        assert_eq!(parcours(false, "qr"), Parcours::Creer { par_qr: true });
    }

    #[test]
    fn creation_par_e_mail() {
        let s = saisie_creation(false, "motdepasse-long-1", "motdepasse-long-1", "", "").unwrap();
        assert_eq!(s.mot_de_passe.as_deref(), Some("motdepasse-long-1"));
        assert!(s.email.is_none() && s.nom_affiche.is_none() && !s.confirmer_rattachement);
        assert!(saisie_creation(false, "court", "court", "", "").is_err());
        assert!(saisie_creation(false, "motdepasse-long-1", "motdepasse-long-2", "", "").is_err());
    }

    #[test]
    fn creation_par_qr_demande_adresse_et_nom() {
        let mdp = "motdepasse-long-1";
        assert!(saisie_creation(true, mdp, mdp, "", "Ada").is_err());
        assert!(saisie_creation(true, mdp, mdp, "a@b", "Ada").is_err());
        assert!(saisie_creation(true, mdp, mdp, "a@b.fr", "  ").is_err());
        let s = saisie_creation(true, mdp, mdp, " a@b.fr ", " Ada ").unwrap();
        assert_eq!(s.email.as_deref(), Some("a@b.fr"));
        assert_eq!(s.nom_affiche.as_deref(), Some("Ada"));
    }

    #[test]
    fn refus_sans_cause() {
        let m = message_erreur(&ApiError::Invalide("jeton expiré".into()));
        assert!(!m.contains("jeton"));
        assert_eq!(m, message_erreur(&ApiError::Introuvable("x".into())));
    }
}
