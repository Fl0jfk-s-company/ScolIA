//! Libellés de l'écran de suppléance (purs, testés).

use chrono::NaiveDate;
use ent_types::absences_personnels::DemandeSuppleanceDto;

/// Codes et libellés du destinataire de la demande (mêmes codes que le serveur).
pub const DESTINATAIRES: &[(&str, &str)] = &[
    ("rectorat", "Rectorat"),
    ("ia_dpe", "IA-IPR / DPE"),
    ("diocese", "Diocèse"),
    ("autre", "Autre employeur"),
];

pub const ISSUES: &[(&str, &str)] = &[
    ("proposee", "Un suppléant est proposé"),
    ("refusee", "Refus"),
    ("sans_suite", "Sans suite"),
];

fn destinataire(code: &str) -> &str {
    DESTINATAIRES
        .iter()
        .find(|d| d.0 == code)
        .map_or(code, |d| d.1)
}

pub fn libelle_etat_demande(etat: &str) -> &'static str {
    match etat {
        "demandee" => "en attente de réponse",
        "proposee" => "suppléant proposé",
        "acceptee" => "suppléant nommé",
        "refusee" => "refusée",
        "sans_suite" => "sans suite",
        "annulee" => "annulée",
        _ => "état inconnu",
    }
}

pub fn libelle_demande(d: &DemandeSuppleanceDto) -> String {
    let mut t = format!(
        "{}, demandée le {} : {}",
        destinataire(&d.destinataire),
        d.demandee_le.format("%d/%m/%Y"),
        libelle_etat_demande(&d.etat)
    );
    if let Some(r) = &d.reference {
        t.push_str(&format!(" (référence {r})"));
    }
    if let Some(s) = d.souhaitee_du {
        t.push_str(&format!(", souhaité à partir du {}", s.format("%d/%m/%Y")));
    }
    t
}

pub fn libelle_etape(etape: &str, a_partir_du: Option<NaiveDate>) -> String {
    let base = match etape {
        "en_recherche" => "en recherche",
        "propose" => "suppléant proposé",
        "nomme" => "suppléant nommé",
        "en_cours" => "suppléance en cours",
        "termine" => "terminé",
        _ => "à préciser",
    };
    match a_partir_du {
        Some(d) if etape != "termine" => format!("{base}, à partir du {}", d.format("%d/%m/%Y")),
        _ => base.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_de_l_etape_et_des_demandes() {
        let d = NaiveDate::from_ymd_opt(2027, 1, 4);
        assert_eq!(
            libelle_etape("nomme", d),
            "suppléant nommé, à partir du 04/01/2027"
        );
        assert_eq!(libelle_etape("termine", d), "terminé");
        assert_eq!(libelle_etat_demande("demandee"), "en attente de réponse");
        assert_eq!(destinataire("diocese"), "Diocèse");
    }
}
