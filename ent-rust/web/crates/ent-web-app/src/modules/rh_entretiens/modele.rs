//! Logique d'écran pure des entretiens professionnels (socle 49, RH8) : libellés et phrases. Le serveur reste l'autorité.

use chrono::NaiveDate;
use ent_types::paie_rh::EntretienDto;
use ent_web_ui::TonEtat;
use uuid::Uuid;

pub fn libelle_type(code: &str) -> &'static str {
    match code {
        "parcours" => "Entretien de parcours professionnel",
        "bilan_8_ans" => "Bilan à huit ans",
        "retour_absence" => "Entretien de retour d'absence",
        "annuel" => "Entretien annuel",
        _ => "Entretien",
    }
}

pub fn ton(en_retard: bool) -> TonEtat {
    if en_retard {
        TonEtat::Mal
    } else {
        TonEtat::Neutre
    }
}

pub fn phrase_echeance(le: NaiveDate, en_retard: bool) -> String {
    let d = le.format("%d/%m/%Y");
    if en_retard {
        format!("À tenir depuis le {d}")
    } else {
        format!("À tenir avant le {d}")
    }
}

pub const TYPES_PLANIFIABLES: [&str; 4] = ["parcours", "bilan_8_ans", "retour_absence", "annuel"];

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "planifie" => "Planifié",
        "tenu" => "Tenu",
        "clos" => "Clos",
        "annule" => "Annulé",
        _ => "État inconnu",
    }
}

pub fn ton_etat(code: &str) -> TonEtat {
    match code {
        "planifie" => TonEtat::Info,
        "tenu" => TonEtat::Avertissement,
        "clos" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    }
}

pub fn peut_tenir(etat: &str) -> bool {
    etat == "planifie"
}

pub fn peut_annuler(etat: &str) -> bool {
    etat == "planifie"
}

/// La partie de l'employeur se rédige tant que l'entretien n'est pas clos ou annulé.
pub fn peut_ecrire(etat: &str) -> bool {
    matches!(etat, "planifie" | "tenu")
}

/// Signer la partie de l'employeur : l'entretien a eu lieu et la partie est écrite mais pas encore signée.
pub fn peut_signer_employeur(e: &EntretienDto) -> bool {
    e.etat == "tenu"
        && e.parties
            .iter()
            .any(|p| p.partie == "employeur" && !p.signee && !p.texte.trim().is_empty())
}

pub fn phrase_entretien(e: &EntretienDto) -> String {
    let d = e.prevu_le.format("%d/%m/%Y");
    match e.tenu_le {
        Some(t) => format!(
            "{} : prévu le {d}, tenu le {}",
            libelle_type(&e.type_entretien),
            t.format("%d/%m/%Y")
        ),
        None => format!("{} : prévu le {d}", libelle_type(&e.type_entretien)),
    }
}

pub fn phrase_signatures(e: &EntretienDto) -> String {
    let etat = |p: &str| match e.parties.iter().find(|x| x.partie == p) {
        Some(x) if x.signee => "signée",
        Some(_) => "rédigée, non signée",
        None => "non rédigée",
    };
    format!(
        "Partie de l'employeur : {} · partie du salarié : {}",
        etat("employeur"),
        etat("salarie")
    )
}

/// Entretien à planifier : (salarié, type, date prévue, reprise). La reprise est obligatoire pour un retour d'absence.
pub fn composer_planification(
    salarie: &str,
    type_entretien: &str,
    prevu: &str,
    reprise: &str,
) -> Result<(Uuid, String, NaiveDate, Option<NaiveDate>), String> {
    let s = Uuid::parse_str(salarie.trim()).map_err(|_| "Choisissez la personne.".to_string())?;
    if !TYPES_PLANIFIABLES.contains(&type_entretien.trim()) {
        return Err("Type d'entretien : à choisir dans la liste.".to_string());
    }
    let p = NaiveDate::parse_from_str(prevu.trim(), "%Y-%m-%d")
        .map_err(|_| "Date prévue : à renseigner.".to_string())?;
    let r = if reprise.trim().is_empty() {
        None
    } else {
        Some(
            NaiveDate::parse_from_str(reprise.trim(), "%Y-%m-%d")
                .map_err(|_| "Date de reprise invalide.".to_string())?,
        )
    };
    if type_entretien.trim() == "retour_absence" && r.is_none() {
        return Err("Un retour d'absence demande la date de reprise.".to_string());
    }
    Ok((s, type_entretien.trim().to_string(), p, r))
}

/// Texte de la partie de l'employeur : de 1 à 4 000 caractères.
pub fn composer_texte(texte: &str) -> Result<String, String> {
    let t = texte.trim();
    if t.is_empty() || t.chars().count() > 4000 {
        return Err("Le compte rendu fait de 1 à 4 000 caractères.".to_string());
    }
    Ok(t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_et_tons() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(phrase_echeance(d, true), "À tenir depuis le 01/12/2026");
        assert_eq!(phrase_echeance(d, false), "À tenir avant le 01/12/2026");
        assert_eq!(ton(true), TonEtat::Mal);
        assert_eq!(ton(false), TonEtat::Neutre);
        assert_eq!(libelle_type("bilan_8_ans"), "Bilan à huit ans");
        assert_eq!(libelle_type("x"), "Entretien");
    }

    fn entretien(etat: &str, parties: Vec<ent_types::paie_rh::EntretienPartieDto>) -> EntretienDto {
        EntretienDto {
            id: Uuid::nil(),
            salarie_id: Uuid::nil(),
            type_entretien: "parcours".into(),
            prevu_le: NaiveDate::from_ymd_opt(2026, 5, 4).unwrap(),
            tenu_le: None,
            etat: etat.into(),
            reprise_le: None,
            parties,
        }
    }

    fn partie(nom: &str, signee: bool) -> ent_types::paie_rh::EntretienPartieDto {
        ent_types::paie_rh::EntretienPartieDto {
            partie: nom.into(),
            texte: "texte".into(),
            signee,
            signee_le: None,
        }
    }

    #[test]
    fn gestes_et_phrases() {
        assert!(peut_tenir("planifie") && !peut_tenir("tenu"));
        assert!(peut_ecrire("tenu") && !peut_ecrire("clos"));
        assert!(peut_signer_employeur(&entretien(
            "tenu",
            vec![partie("employeur", false)]
        )));
        assert!(!peut_signer_employeur(&entretien(
            "tenu",
            vec![partie("employeur", true)]
        )));
        assert!(!peut_signer_employeur(&entretien(
            "planifie",
            vec![partie("employeur", false)]
        )));
        assert_eq!(
            phrase_entretien(&entretien("planifie", vec![])),
            "Entretien de parcours professionnel : prévu le 04/05/2026"
        );
        assert_eq!(
            phrase_signatures(&entretien("tenu", vec![partie("employeur", true)])),
            "Partie de l'employeur : signée · partie du salarié : non rédigée"
        );
        assert_eq!(libelle_etat("clos"), "Clos");
    }

    #[test]
    fn saisies() {
        let s = Uuid::from_u128(4).to_string();
        assert!(composer_planification(&s, "parcours", "2026-05-04", "").is_ok());
        assert!(composer_planification(&s, "retour_absence", "2026-05-04", "").is_err());
        assert!(composer_planification(&s, "retour_absence", "2026-05-04", "2026-05-01").is_ok());
        assert!(composer_planification("", "parcours", "2026-05-04", "").is_err());
        assert!(composer_planification(&s, "zz", "2026-05-04", "").is_err());
        assert!(composer_planification(&s, "parcours", "", "").is_err());
        assert_eq!(composer_texte("  bien  ").unwrap(), "bien");
        assert!(composer_texte("  ").is_err());
        assert!(composer_texte(&"a".repeat(4001)).is_err());
    }
}
