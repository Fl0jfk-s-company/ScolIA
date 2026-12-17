//! Logique pure des écrans « certifications » et « cérémonie de remise » (socle 38, EX14 et EX15) : libellés, contrôles de
//! saisie avant envoi, transitions proposées. Sans Leptos ni réseau ; le serveur reste l'autorité (droits, états, accord).

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use ent_web_api::{CeremonieDto, MonInvitationDto, NouveauPassageDto, NouvelleCeremonieDto};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::noyau::temps::paris_vers_utc;

pub fn libelle_resultat(r: &str) -> &'static str {
    match r {
        "reussi" => "Réussi",
        "echoue" => "Non réussi",
        "absent" => "Absent",
        _ => "Inconnu",
    }
}

pub fn ton_resultat(r: &str) -> TonEtat {
    match r {
        "reussi" => TonEtat::Ok,
        "echoue" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn options_resultat() -> Vec<(String, String)> {
    ["reussi", "echoue", "absent"]
        .iter()
        .map(|r| ((*r).to_string(), libelle_resultat(r).to_string()))
        .collect()
}

/// Contrôle du formulaire « enregistrer un passage » ; le serveur contrôle encore le référentiel et l'unicité de la réussite.
pub fn valider_passage(
    certification: &str,
    eleve: Option<Uuid>,
    date: &str,
    resultat: &str,
    niveau: &str,
) -> Result<NouveauPassageDto, String> {
    let certification_id = certification
        .parse::<Uuid>()
        .map_err(|_| "Choisissez une certification.".to_string())?;
    let eleve_id = eleve.ok_or_else(|| "Choisissez un élève.".to_string())?;
    let passe_le = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Saisissez la date du passage.".to_string())?;
    if !["reussi", "echoue", "absent"].contains(&resultat) {
        return Err("Choisissez un résultat.".into());
    }
    let niveau = niveau.trim();
    if niveau.chars().count() > 40 {
        return Err("Le niveau fait 40 caractères au plus.".into());
    }
    Ok(NouveauPassageDto {
        certification_id,
        eleve_id,
        passe_le,
        resultat: resultat.to_string(),
        niveau: (!niveau.is_empty()).then(|| niveau.to_string()),
    })
}

/// Motif obligatoire d'une annulation (300 caractères au plus).
pub fn controle_motif(motif: &str) -> Result<String, String> {
    let m = motif.trim();
    if m.is_empty() {
        Err("Le motif est obligatoire.".into())
    } else if m.chars().count() > 300 {
        Err("Le motif fait 300 caractères au plus.".into())
    } else {
        Ok(m.to_string())
    }
}

pub fn libelle_etat_ceremonie(e: &str) -> &'static str {
    match e {
        "preparee" => "En préparation",
        "convoquee" => "Convocations envoyées",
        "tenue" => "Tenue",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn ton_etat_ceremonie(e: &str) -> TonEtat {
    match e {
        "convoquee" => TonEtat::Info,
        "tenue" => TonEtat::Ok,
        "annulee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

/// Les transitions que l'écran propose (code envoyé, libellé du bouton). Le serveur refuse les autres.
pub fn transitions(etat: &str) -> Vec<(&'static str, &'static str)> {
    match etat {
        "preparee" => vec![("convoquee", "Convoquer"), ("annulee", "Annuler")],
        "convoquee" => vec![("tenue", "Marquer comme tenue"), ("annulee", "Annuler")],
        _ => vec![],
    }
}

/// Contrôle du formulaire « créer une cérémonie » ; jour et heure saisis en heure de Paris.
pub fn valider_ceremonie(
    titre: &str,
    lieu: &str,
    jour: &str,
    heure: &str,
) -> Result<NouvelleCeremonieDto, String> {
    let titre = titre.trim();
    if titre.is_empty() || titre.chars().count() > 160 {
        return Err("Le titre est obligatoire (160 caractères au plus).".into());
    }
    let lieu = lieu.trim();
    if lieu.chars().count() > 160 {
        return Err("Le lieu fait 160 caractères au plus.".into());
    }
    let jour = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Saisissez le jour de la cérémonie.".to_string())?;
    let heure = NaiveTime::parse_from_str(heure.trim(), "%H:%M")
        .map_err(|_| "Saisissez l'heure de la cérémonie.".to_string())?;
    Ok(NouvelleCeremonieDto {
        titre: titre.to_string(),
        lieu: (!lieu.is_empty()).then(|| lieu.to_string()),
        a_lieu_le: paris_vers_utc(NaiveDateTime::new(jour, heure)),
    })
}

pub fn libelle_presence(p: &str) -> &'static str {
    match p {
        "confirmee" => "Présence confirmée",
        "declinee" => "Ne viendra pas",
        _ => "Réponse attendue",
    }
}

/// Du plus récent au plus ancien.
pub fn trier_ceremonies(l: &[CeremonieDto]) -> Vec<CeremonieDto> {
    let mut v = l.to_vec();
    v.sort_by_key(|c| std::cmp::Reverse(c.a_lieu_le));
    v
}

/// Ce que la famille peut faire sur une invitation, d'après ce que le serveur a rendu (même règle que le serveur : un majeur
/// répond et s'oppose seul, un mineur est représenté par un responsable pour l'accord et l'opposition).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionsInvitation {
    /// Un responsable peut donner ou retirer l'accord de publication (mineur seulement).
    pub accord: bool,
    /// L'opposition se dépose ou se lève (élève majeur, ou responsable d'un mineur).
    pub opposition: bool,
    pub presence: bool,
}

/// `est_eleve` : la personne connectée est l'élève lui-même. Le serveur refuse ce que l'écran ne propose pas.
pub fn actions_invitation(i: &MonInvitationDto, est_eleve: bool) -> ActionsInvitation {
    let ouverte = i.etat == "convoquee";
    ActionsInvitation {
        accord: ouverte && !i.majeur && !est_eleve,
        opposition: i.etat != "annulee" && i.etat != "tenue" && (i.majeur == est_eleve),
        presence: ouverte && !(i.majeur && !est_eleve),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};

    fn inv(etat: &str, majeur: bool) -> MonInvitationDto {
        MonInvitationDto {
            ceremonie_id: Uuid::nil(),
            titre: "t".into(),
            lieu: None,
            a_lieu_le: DateTime::<Utc>::from_timestamp(0, 0).unwrap(),
            etat: etat.into(),
            presence: "attendue".into(),
            accord_responsable: false,
            opposition: false,
            majeur,
        }
    }

    #[test]
    fn passage_valide_ou_explique() {
        let c = Uuid::from_u128(7).to_string();
        let e = Some(Uuid::from_u128(7));
        let p = valider_passage(&c, e, "2026-05-20", "reussi", " Avancé ").unwrap();
        assert_eq!(p.niveau.as_deref(), Some("Avancé"));
        assert!(valider_passage("", e, "2026-05-20", "reussi", "").is_err());
        assert!(valider_passage(&c, None, "2026-05-20", "reussi", "").is_err());
        assert!(valider_passage(&c, e, "demain", "reussi", "").is_err());
        assert!(valider_passage(&c, e, "2026-05-20", "super", "").is_err());
        assert!(valider_passage(&c, e, "2026-05-20", "absent", &"x".repeat(41)).is_err());
        assert!(valider_passage(&c, e, "2026-05-20", "absent", "")
            .unwrap()
            .niveau
            .is_none());
    }

    #[test]
    fn motif_obligatoire() {
        assert!(controle_motif("   ").is_err());
        assert_eq!(
            controle_motif(" erreur de saisie ").unwrap(),
            "erreur de saisie"
        );
        assert!(controle_motif(&"x".repeat(301)).is_err());
    }

    #[test]
    fn transitions_proposees() {
        assert_eq!(transitions("preparee").len(), 2);
        assert!(transitions("tenue").is_empty());
        assert!(transitions("annulee").is_empty());
        assert!(!transitions("convoquee")
            .iter()
            .any(|(v, _)| *v == "convoquee"));
    }

    #[test]
    fn ceremonie_en_heure_de_paris() {
        let c = valider_ceremonie(" Remise ", "", "2026-07-03", "18:30").unwrap();
        assert_eq!(c.titre, "Remise");
        assert!(c.lieu.is_none());
        // Juillet : Paris est en UTC+2.
        assert_eq!(c.a_lieu_le.to_rfc3339(), "2026-07-03T16:30:00+00:00");
        assert!(valider_ceremonie("", "", "2026-07-03", "18:30").is_err());
        assert!(valider_ceremonie("a", "", "3 juillet", "18:30").is_err());
        assert!(valider_ceremonie("a", "", "2026-07-03", "tard").is_err());
    }

    #[test]
    fn actions_selon_qui_et_age() {
        // Mineur : le responsable donne l'accord, dépose l'opposition et répond ; l'élève mineur peut seulement répondre.
        let m = inv("convoquee", false);
        assert_eq!(
            actions_invitation(&m, false),
            ActionsInvitation {
                accord: true,
                opposition: true,
                presence: true
            }
        );
        assert_eq!(
            actions_invitation(&m, true),
            ActionsInvitation {
                accord: false,
                opposition: false,
                presence: true
            }
        );
        // Majeur : lui seul décide, jamais d'accord de responsable.
        let g = inv("convoquee", true);
        assert_eq!(
            actions_invitation(&g, true),
            ActionsInvitation {
                accord: false,
                opposition: true,
                presence: true
            }
        );
        assert_eq!(
            actions_invitation(&g, false),
            ActionsInvitation {
                accord: false,
                opposition: false,
                presence: false
            }
        );
        // Cérémonie tenue ou annulée : plus rien.
        assert_eq!(
            actions_invitation(&inv("tenue", false), false),
            ActionsInvitation {
                accord: false,
                opposition: false,
                presence: false
            }
        );
        assert!(!actions_invitation(&inv("annulee", true), true).opposition);
    }
}
