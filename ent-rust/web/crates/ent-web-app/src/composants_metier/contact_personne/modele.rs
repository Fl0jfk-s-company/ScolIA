//! Logique pure des préférences de contact, des consentements et de la vérification par code.

use ent_types::dossier::{ConsentementDto, PreferencesDto};

/// Libellé d'un objet de consentement ; un objet inconnu reste lisible.
pub fn libelle_consentement(objet: &str) -> &str {
    match objet {
        "diffusion_associations_parents" => {
            "Communiquer mes coordonnées aux associations de parents d'élèves"
        }
        "diffusion_transport" => {
            "Communiquer mes coordonnées à l'organisateur du transport scolaire"
        }
        "photo_remise" => "Conserver ma photo pour me reconnaître à la remise de l'élève",
        "annuaire_parents_classe" => "Figurer dans l'annuaire des parents de la classe",
        autre => autre,
    }
}

/// Réponse en vigueur pour un objet : la plus récente non retirée.
pub fn en_vigueur<'a>(liste: &'a [ConsentementDto], objet: &str) -> Option<&'a ConsentementDto> {
    liste
        .iter()
        .filter(|c| c.objet == objet && c.retire_le.is_none())
        .max_by_key(|c| c.du)
}

/// Phrase d'état d'un objet.
pub fn etat_consentement(c: Option<&ConsentementDto>) -> String {
    match c {
        None => "Pas de réponse".into(),
        Some(c) => {
            let quoi = if c.reponse == "accorde" {
                "Accordé"
            } else {
                "Refusé"
            };
            format!("{quoi} le {}", c.du.format("%d/%m/%Y"))
        }
    }
}

/// Saisie des préférences de contact.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisiePreferences {
    pub langue: String,
    pub sans_email: bool,
    pub sans_sms: bool,
    pub courrier_papier: bool,
    pub gros_caracteres: bool,
    pub pas_d_appel_vocal: bool,
    pub interprete: bool,
}

pub fn saisie_depuis(p: &PreferencesDto) -> SaisiePreferences {
    let refuse = |c: &str| p.canaux_refuses.iter().any(|x| x == c);
    let besoin = |c: &str| p.accessibilite.iter().any(|x| x == c);
    SaisiePreferences {
        langue: p.langue.clone().unwrap_or_default(),
        sans_email: refuse("email"),
        sans_sms: refuse("sms"),
        courrier_papier: p.courrier_papier,
        gros_caracteres: besoin("gros_caracteres"),
        pas_d_appel_vocal: besoin("pas_d_appel_vocal"),
        interprete: besoin("interprete"),
    }
}

/// Corps à envoyer. Les horaires et le fuseau, non édités ici, sont conservés tels quels.
pub fn preferences_a_envoyer(
    s: &SaisiePreferences,
    avant: &PreferencesDto,
) -> Result<PreferencesDto, String> {
    if s.sans_email && s.sans_sms && !s.courrier_papier {
        return Err(
            "Gardez au moins un moyen d'être prévenu : e-mail, SMS ou courrier papier.".into(),
        );
    }
    let choisis = |l: &[(bool, &str)]| -> Vec<String> {
        l.iter()
            .filter(|(c, _)| *c)
            .map(|(_, v)| v.to_string())
            .collect()
    };
    let langue = s.langue.trim();
    Ok(PreferencesDto {
        langue: (!langue.is_empty()).then(|| langue.to_string()),
        canaux_refuses: choisis(&[(s.sans_email, "email"), (s.sans_sms, "sms")]),
        courrier_papier: s.courrier_papier,
        accessibilite: choisis(&[
            (s.gros_caracteres, "gros_caracteres"),
            (s.pas_d_appel_vocal, "pas_d_appel_vocal"),
            (s.interprete, "interprete"),
        ]),
        joignable: avant.joignable.clone(),
        fuseau: avant.fuseau.clone(),
        maj_le: None,
    })
}

/// Seuls un e-mail et un portable se vérifient par code.
pub fn verifiable(type_: &str) -> bool {
    matches!(type_, "email" | "mobile")
}

/// Code à six chiffres (les espaces de recopie sont retirés).
pub fn code_saisi(texte: &str) -> Result<String, String> {
    let c: String = texte.chars().filter(|c| !c.is_whitespace()).collect();
    if c.len() == 6 && c.chars().all(|x| x.is_ascii_digit()) {
        Ok(c)
    } else {
        Err("Le code comporte six chiffres.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn au_moins_un_moyen_de_prevenir() {
        let mut s = SaisiePreferences {
            sans_email: true,
            sans_sms: true,
            ..Default::default()
        };
        assert!(preferences_a_envoyer(&s, &PreferencesDto::default()).is_err());
        s.courrier_papier = true;
        let p = preferences_a_envoyer(&s, &PreferencesDto::default()).unwrap();
        assert_eq!(p.canaux_refuses, ["email", "sms"]);
    }

    #[test]
    fn les_horaires_sont_conserves() {
        let avant = PreferencesDto {
            fuseau: Some("Europe/Paris".into()),
            joignable: Some(serde_json::json!([{"jours":[1],"de":"08:00","a":"12:00"}])),
            ..Default::default()
        };
        let p = preferences_a_envoyer(&SaisiePreferences::default(), &avant).unwrap();
        assert_eq!(p.fuseau, avant.fuseau);
        assert_eq!(p.joignable, avant.joignable);
    }

    #[test]
    fn code_a_six_chiffres() {
        assert_eq!(code_saisi(" 123 456 ").unwrap(), "123456");
        assert!(code_saisi("12345").is_err());
        assert!(code_saisi("12345a").is_err());
    }
}
