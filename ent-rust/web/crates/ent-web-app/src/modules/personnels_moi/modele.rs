//! Logique d'écran pure de « Mon espace » du personnel (socle 6, lot P11f, PRS-08 à PRS-10) : retrouver sa propre
//! fiche, valider la pause de notifications, ranger les contacts d'urgence. Le serveur reste l'autorité.

use chrono::{Duration, NaiveDate};
use ent_types::personnels::{AgentResumeDto, ContactUrgenceAgentDto};
use uuid::Uuid;

/// Durée maximale d'une pause de notifications (même borne que le serveur : au-delà, on suspend l'accès).
pub const PAUSE_MAX_JOURS: i64 = 366;

/// Rangs de contacts d'urgence proposés.
pub const RANGS: [i16; 3] = [1, 2, 3];

/// Ma fiche d'agent dans l'annuaire : l'entrée rattachée à mon compte.
pub fn mon_agent(annuaire: &[AgentResumeDto], user_id: Uuid) -> Option<Uuid> {
    annuaire
        .iter()
        .find(|a| a.user_id == Some(user_id))
        .map(|a| a.agent_id)
}

/// Date de reprise saisie : future et au plus un an.
pub fn valider_pause(saisie: &str, aujourdhui: NaiveDate) -> Result<NaiveDate, String> {
    let jour = NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date de reprise des notifications.".to_string())?;
    if jour <= aujourdhui {
        return Err("La date de reprise doit être dans le futur.".to_string());
    }
    if jour > aujourdhui + Duration::days(PAUSE_MAX_JOURS) {
        return Err(
            "Une pause dure au plus un an ; au-delà, suspendez votre accès auprès de la direction."
                .to_string(),
        );
    }
    Ok(jour)
}

pub fn phrase_pause(jusqu_au: Option<NaiveDate>, aujourdhui: NaiveDate) -> String {
    match jusqu_au {
        Some(d) if d > aujourdhui => format!(
            "Notifications en pause jusqu'au {}. Les avis de sécurité restent envoyés.",
            d.format("%d/%m/%Y")
        ),
        _ => "Notifications actives.".to_string(),
    }
}

/// Contact de rang donné, s'il existe.
pub fn contact_du_rang(
    contacts: &[ContactUrgenceAgentDto],
    rang: i16,
) -> Option<&ContactUrgenceAgentDto> {
    contacts.iter().find(|c| c.ordre == rang)
}

/// Premier rang libre (1 à 3), pour proposer l'ajout d'un nouveau contact.
pub fn premier_rang_libre(contacts: &[ContactUrgenceAgentDto]) -> Option<i16> {
    RANGS
        .iter()
        .copied()
        .find(|r| contact_du_rang(contacts, *r).is_none())
}

/// Valide la saisie d'un contact : nom et téléphone obligatoires.
pub fn valider_contact(nom: &str, telephone: &str) -> Result<(), String> {
    if nom.trim().is_empty() {
        return Err("Indiquez le nom du contact.".to_string());
    }
    if telephone.trim().is_empty() {
        return Err("Indiquez le numéro de téléphone du contact.".to_string());
    }
    Ok(())
}

/// Texte facultatif : vide devient `None`.
pub fn facultatif(texte: &str) -> Option<String> {
    let t = texte.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub fn phrase_photo(collegues: bool, eleves: bool, familles: bool) -> String {
    let mut qui = Vec::new();
    if collegues {
        qui.push("vos collègues");
    }
    if eleves {
        qui.push("les élèves");
    }
    if familles {
        qui.push("les familles");
    }
    if qui.is_empty() {
        "Votre photo n'est visible de personne.".to_string()
    } else {
        format!("Votre photo est visible de : {}.", qui.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    fn agent(user: Option<Uuid>) -> AgentResumeDto {
        AgentResumeDto {
            agent_id: Uuid::from_u128(7),
            nom_affiche: "Alex Martin".into(),
            fonction_code: None,
            fonction_libelle: None,
            famille: None,
            etat: "actif".into(),
            email: None,
            user_id: user,
            identite_restreinte: false,
        }
    }

    fn contact(ordre: i16) -> ContactUrgenceAgentDto {
        ContactUrgenceAgentDto {
            id: Uuid::nil(),
            ordre,
            nom: "Dupont".into(),
            prenom: None,
            lien: None,
            telephone: "0102030405".into(),
        }
    }

    #[test]
    fn ma_fiche_est_celle_rattachee_a_mon_compte() {
        let moi = Uuid::from_u128(1);
        let liste = vec![agent(Some(Uuid::from_u128(2))), agent(Some(moi))];
        assert_eq!(mon_agent(&liste, moi), Some(Uuid::from_u128(7)));
        assert_eq!(mon_agent(&liste, Uuid::from_u128(9)), None);
        assert_eq!(mon_agent(&[agent(None)], moi), None);
    }

    #[test]
    fn la_pause_est_future_et_au_plus_un_an() {
        let t = jour(12, 4);
        assert_eq!(valider_pause("2026-12-20", t), Ok(jour(12, 20)));
        assert!(valider_pause("2026-12-04", t)
            .unwrap_err()
            .contains("futur"));
        assert!(valider_pause("2026-12-01", t).is_err());
        assert!(valider_pause("pas une date", t)
            .unwrap_err()
            .contains("Indiquez"));
        assert!(valider_pause("2027-12-05", t).is_ok());
        assert!(valider_pause("2027-12-06", t)
            .unwrap_err()
            .contains("un an"));
    }

    #[test]
    fn la_phrase_de_pause_distingue_actif_et_en_pause() {
        let t = jour(12, 4);
        assert_eq!(phrase_pause(None, t), "Notifications actives.");
        assert_eq!(phrase_pause(Some(jour(12, 1)), t), "Notifications actives.");
        assert!(phrase_pause(Some(jour(12, 20)), t).contains("20/12/2026"));
        assert!(phrase_pause(Some(jour(12, 20)), t).contains("avis de sécurité"));
    }

    #[test]
    fn les_rangs_de_contact_se_remplissent_dans_l_ordre() {
        assert_eq!(premier_rang_libre(&[]), Some(1));
        assert_eq!(premier_rang_libre(&[contact(1), contact(3)]), Some(2));
        assert_eq!(
            premier_rang_libre(&[contact(1), contact(2), contact(3)]),
            None
        );
        assert!(contact_du_rang(&[contact(2)], 2).is_some());
        assert!(contact_du_rang(&[contact(2)], 1).is_none());
    }

    #[test]
    fn un_contact_exige_nom_et_telephone() {
        assert!(valider_contact("Dupont", "0102030405").is_ok());
        assert!(valider_contact(" ", "0102030405")
            .unwrap_err()
            .contains("nom"));
        assert!(valider_contact("Dupont", "")
            .unwrap_err()
            .contains("téléphone"));
        assert_eq!(facultatif("  "), None);
        assert_eq!(facultatif(" mère "), Some("mère".to_string()));
    }

    #[test]
    fn la_phrase_de_photo_liste_les_lecteurs() {
        assert_eq!(
            phrase_photo(false, false, false),
            "Votre photo n'est visible de personne."
        );
        assert_eq!(
            phrase_photo(true, false, true),
            "Votre photo est visible de : vos collègues, les familles."
        );
    }
}
