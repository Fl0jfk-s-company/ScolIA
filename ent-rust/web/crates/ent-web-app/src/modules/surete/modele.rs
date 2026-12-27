//! Logique d'écran de l'accueil, des sorties au portail et de la mise en sûreté (sans Leptos ni réseau).

use chrono::{NaiveTime, Timelike};
use ent_types::accueil::VisiteSaisieDto;

pub const MOTIFS_VISITE: [(&str, &str); 9] = [
    ("rendez_vous", "Rendez-vous"),
    ("parent", "Parent"),
    ("candidat_famille", "Famille candidate"),
    ("livraison", "Livraison"),
    ("prestataire", "Prestataire"),
    ("intervenant", "Intervenant"),
    ("inspection", "Inspection"),
    ("officiel", "Officiel"),
    ("autre", "Autre"),
];

pub const MOTIFS_REMISE: [(&str, &str); 5] = [
    ("fin_de_journee", "Fin de journée"),
    ("sortie_anticipee", "Sortie anticipée"),
    ("rendez_vous", "Rendez-vous"),
    ("maladie_famille", "Maladie ou motif familial"),
    ("autre", "Autre"),
];

pub const ALERTES: [(&str, &str); 5] = [
    ("incendie", "Incendie"),
    ("intrusion", "Intrusion"),
    ("confinement", "Confinement"),
    ("evacuation", "Évacuation"),
    ("autre", "Autre"),
];

pub fn libelle(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

/// Le créneau de sortie du moment : matin avant 11 h, midi avant 15 h, soir ensuite.
pub fn creneau_du_moment(maintenant: NaiveTime) -> &'static str {
    match maintenant.hour() {
        0..=10 => "matin",
        11..=14 => "midi",
        _ => "soir",
    }
}

/// Une visite à enregistrer : nom, prénom et service visité sont exigés par la base.
#[allow(clippy::too_many_arguments)]
pub fn corps_visite(
    nom: &str,
    prenom: &str,
    organisme: &str,
    motif: &str,
    service: &str,
    badge: &str,
    piece: bool,
    accompagnants: &str,
) -> Result<VisiteSaisieDto, String> {
    let requis = |v: &str, m: &str| {
        Some(v.trim().to_string())
            .filter(|t| !t.is_empty())
            .ok_or_else(|| m.to_string())
    };
    let facultatif = |v: &str| Some(v.trim().to_string()).filter(|t| !t.is_empty());
    let nb_accompagnants = match accompagnants.trim() {
        "" => 0,
        t => t
            .parse::<i16>()
            .ok()
            .filter(|n| *n >= 0)
            .ok_or_else(|| "Le nombre d'accompagnants n'est pas valide.".to_string())?,
    };
    Ok(VisiteSaisieDto {
        nom: requis(nom, "Indiquez le nom du visiteur.")?,
        prenom: requis(prenom, "Indiquez le prénom du visiteur.")?,
        organisme: facultatif(organisme),
        motif: motif.to_string(),
        visite_user_id: None,
        service_visite: Some(requis(
            service,
            "Indiquez la personne ou le service visité.",
        )?),
        badge_numero: facultatif(badge),
        piece_verifiee: piece,
        nb_accompagnants,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_visite_sans_service_visite_est_refusee_avant_envoi() {
        assert!(corps_visite("Durand", "Paul", "", "parent", " ", "", false, "").is_err());
        let v = corps_visite(
            "Durand",
            "Paul",
            "",
            "parent",
            "Vie scolaire",
            "",
            true,
            "2",
        )
        .unwrap();
        assert_eq!(v.nb_accompagnants, 2);
        assert!(v.badge_numero.is_none());
    }

    #[test]
    fn le_creneau_suit_l_heure() {
        let h = |n| NaiveTime::from_hms_opt(n, 0, 0).unwrap();
        assert_eq!(creneau_du_moment(h(8)), "matin");
        assert_eq!(creneau_du_moment(h(12)), "midi");
        assert_eq!(creneau_du_moment(h(17)), "soir");
    }
}
