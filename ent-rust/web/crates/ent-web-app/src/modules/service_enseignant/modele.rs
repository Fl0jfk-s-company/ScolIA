//! Règles d'affichage pures du service d'un enseignant (socle 6, lot P8). Aucun montant, aucun grade (R-P11).

use ent_types::personnels_prevision::{
    libelle_code, ComposanteServiceDto, EtatServiceDto, MissionRemunereeDto,
    RemunerationMissionBody, ServiceDuDto, COMPOSANTES_SERVICE, REMUNERATIONS_MISSION,
    UNITES_REMUNERATION,
};
use ent_web_ui::TonEtat;

use crate::modules::preparation_annee::modele::{heures, lire_heures};

pub fn options(liste: &[(&'static str, &'static str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

/// « 18 h dues ici, 19,5 h comptées : 1,5 h supplémentaire à l'année »
pub fn phrase_service(s: &ServiceDuDto) -> (String, TonEtat) {
    let Some(du) = s.du_ici else {
        return (
            format!("{} de cours, obligation non saisie", heures(s.attribuees)),
            TonEtat::Avertissement,
        );
    };
    let base = format!("{} dues ici, {} comptées", heures(du), heures(s.comptees));
    match s.ecart.unwrap_or(0.0) {
        e if e < 0.0 => (
            format!("{base} : il manque {}", heures(-e)),
            TonEtat::Avertissement,
        ),
        e if e > 0.0 => (
            format!("{base} : {} en heures supplémentaires année", heures(e)),
            TonEtat::Info,
        ),
        _ => (base, TonEtat::Ok),
    }
}

pub fn phrase_composante(c: &ComposanteServiceDto) -> String {
    let sens = match c.nature.as_str() {
        "ponderation" => "comptées en plus",
        _ => "en moins à faire ici",
    };
    format!(
        "{} ({}) : {} {sens}",
        libelle_code(COMPOSANTES_SERVICE, &c.nature),
        c.libelle,
        heures(c.heures)
    )
}

pub fn statut_etat(statut: &str) -> (&'static str, TonEtat) {
    match statut {
        "a_envoyer" => ("À envoyer", TonEtat::Avertissement),
        "a_signer" => ("À signer par l'enseignant", TonEtat::Avertissement),
        "a_contresigner" => ("À contresigner par la direction", TonEtat::Avertissement),
        "signe" => ("Signé", TonEtat::Ok),
        "refuse" => ("Refusé", TonEtat::Mal),
        _ => ("N'est plus valable", TonEtat::Neutre),
    }
}

/// Faut-il (ré)envoyer un état de service ? Oui s'il n'y en a pas de valable, ou si le service a changé depuis.
pub fn a_envoyer(s: &ServiceDuDto) -> bool {
    s.obligation_hebdo.is_some()
        && s.etat.as_ref().is_none_or(|e| {
            e.depasse || matches!(e.statut.as_str(), "a_envoyer" | "refuse" | "caduc")
        })
}

pub fn phrase_etat(e: &EtatServiceDto) -> String {
    match e.depasse {
        true => format!("Version {}, le service a changé depuis", e.version),
        false => format!("Version {}", e.version),
    }
}

/// « Heures supplémentaires effectives, 12 heures » ; « Nature à préciser » sans saisie.
pub fn phrase_remuneration(m: &MissionRemunereeDto) -> String {
    let Some(n) = &m.nature else {
        return "Nature à préciser".into();
    };
    let nature = libelle_code(REMUNERATIONS_MISSION, n);
    match (m.volume, &m.unite) {
        (Some(v), Some(u)) => {
            let v = heures(v).trim_end_matches(" h").to_string();
            format!(
                "{nature}, {v} {}",
                libelle_code(UNITES_REMUNERATION, u).to_lowercase()
            )
        }
        _ => nature,
    }
}

pub fn corps_remuneration(
    nature: &str,
    volume: &str,
    unite: &str,
) -> Result<RemunerationMissionBody, &'static str> {
    let volume = lire_heures(volume).map_err(|_| "Écrivez un volume, par exemple 12.")?;
    let nature = Some(nature.to_string()).filter(|n| !n.is_empty());
    if volume.is_some() && nature.as_deref().is_none_or(|n| n == "aucune") {
        return Err("Choisissez d'abord la nature de la rémunération.");
    }
    Ok(RemunerationMissionBody {
        nature,
        unite: volume.map(|_| unite.to_string()),
        volume,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn service(du: Option<f64>, comptees: f64) -> ServiceDuDto {
        ServiceDuDto {
            agent_id: Uuid::nil(),
            agent: "Ana Paz".into(),
            saisi: true,
            obligation_hebdo: du,
            composantes: vec![],
            du_ici: du,
            attribuees: comptees,
            comptees,
            ecart: du.map(|d| comptees - d),
            heures_sup_annee: 0.0,
            etat: None,
        }
    }

    #[test]
    fn la_phrase_du_service_dit_l_ecart() {
        assert!(phrase_service(&service(Some(18.0), 19.5))
            .0
            .ends_with("1,5 h en heures supplémentaires année"));
        assert!(phrase_service(&service(Some(18.0), 16.0))
            .0
            .ends_with("il manque 2 h"));
        assert_eq!(phrase_service(&service(Some(18.0), 18.0)).1, TonEtat::Ok);
        assert!(phrase_service(&service(None, 4.0))
            .0
            .contains("obligation non saisie"));
    }

    #[test]
    fn un_etat_se_renvoie_seulement_s_il_le_faut() {
        let mut s = service(Some(18.0), 18.0);
        assert!(a_envoyer(&s));
        let etat = |statut: &str, depasse: bool| EtatServiceDto {
            id: Uuid::nil(),
            version: 1,
            prepare_le: chrono::DateTime::UNIX_EPOCH,
            document_id: None,
            statut: statut.into(),
            reserves: None,
            depasse,
        };
        s.etat = Some(etat("signe", false));
        assert!(!a_envoyer(&s));
        s.etat = Some(etat("signe", true));
        assert!(a_envoyer(&s));
        s.etat = Some(etat("refuse", false));
        assert!(a_envoyer(&s));
        assert!(
            !a_envoyer(&service(None, 18.0)),
            "sans obligation, le serveur refuserait"
        );
    }

    #[test]
    fn la_remuneration_ne_porte_ni_montant_ni_volume_sans_nature() {
        let b = corps_remuneration("hse", "12", "heures").unwrap();
        assert_eq!((b.volume, b.unite.as_deref()), (Some(12.0), Some("heures")));
        assert_eq!(corps_remuneration("imp", "", "taux").unwrap().unite, None);
        assert!(corps_remuneration("", "12", "heures").is_err());
        assert!(corps_remuneration("aucune", "12", "heures").is_err());
        assert_eq!(corps_remuneration("", "", "heures").unwrap().nature, None);
    }
}
