//! Logique d'écran pure du suivi des agents de la collectivité (socle 49, RH26) : habilitations, EPI, accidents de service,
//! export mensuel. **Aucune paie** et **aucune donnée médicale** : un accident n'est qu'un fait (date, lieu, catégorie).

use chrono::NaiveDate;
use ent_types::paie_rh::{AccidentServiceDto, EpiDto, HabilitationDto};
use ent_web_ui::TonEtat;

use crate::noyau::phrases_rh::date_courte;

pub fn libelle_habilitation(code: &str) -> &'static str {
    match code {
        "electrique" => "Habilitation électrique",
        "caces" => "CACES",
        "sst" => "Sauveteur secouriste du travail",
        "incendie" => "Sécurité incendie",
        "hygiene_alimentaire" => "Hygiène alimentaire",
        "travail_en_hauteur" => "Travail en hauteur",
        "produits_chimiques" => "Produits chimiques",
        _ => "Autre habilitation",
    }
}

pub fn libelle_epi(code: &str) -> &'static str {
    match code {
        "chaussures" => "Chaussures de sécurité",
        "gants" => "Gants",
        "casque" => "Casque",
        "vetement" => "Vêtement de travail",
        "protection_auditive" => "Protection auditive",
        "lunettes" => "Lunettes",
        "masque" => "Masque",
        _ => "Autre équipement",
    }
}

pub fn libelle_lieu(code: &str) -> &'static str {
    match code {
        "etablissement" => "dans l'établissement",
        "trajet" => "sur le trajet",
        "exterieur" => "à l'extérieur",
        _ => "lieu inconnu",
    }
}

pub fn libelle_categorie_accident(code: &str) -> &'static str {
    match code {
        "chute" => "Chute",
        "manutention" => "Manutention",
        "outil" => "Outil",
        "circulation" => "Circulation",
        "produit" => "Produit",
        _ => "Autre",
    }
}

pub fn phrase_habilitation(h: &HabilitationDto) -> String {
    match h.valide_jusqu_au {
        Some(d) if h.expiree => format!("Expirée depuis le {}", date_courte(d)),
        Some(d) => format!("Valable jusqu'au {}", date_courte(d)),
        None => "Sans date d'expiration".to_string(),
    }
}

pub fn ton_habilitation(h: &HabilitationDto) -> TonEtat {
    if h.expiree {
        TonEtat::Mal
    } else {
        TonEtat::Ok
    }
}

pub fn phrase_epi(e: &EpiDto) -> String {
    let remis = format!("remis le {}", date_courte(e.remis_le));
    match e.a_renouveler_le {
        Some(d) if e.a_renouveler => format!("{remis} · à renouveler depuis le {}", date_courte(d)),
        Some(d) => format!("{remis} · à renouveler le {}", date_courte(d)),
        None => remis,
    }
}

pub fn phrase_accident(a: &AccidentServiceDto) -> String {
    format!(
        "{} {} le {}",
        libelle_categorie_accident(&a.categorie),
        libelle_lieu(&a.lieu),
        date_courte(a.survenu_le)
    )
}

pub fn phrase_transmission(a: &AccidentServiceDto) -> String {
    match a.transmis_collectivite_le {
        Some(d) => format!("Transmis à la collectivité le {}", date_courte(d)),
        None => "Pas encore transmis à la collectivité".to_string(),
    }
}

/// Fin de la fenêtre « expirent bientôt » : 90 jours.
pub fn fenetre_expiration(au: NaiveDate) -> NaiveDate {
    au + chrono::Duration::days(90)
}

pub fn phrase_export(nb_lignes: usize) -> String {
    match nb_lignes {
        0 => "Aucune absence à transmettre pour ce mois.".to_string(),
        1 => "1 absence à transmettre.".to_string(),
        n => format!("{n} absences à transmettre."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn habilitations() {
        let mut h = HabilitationDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            type_habilitation: "electrique".into(),
            obtenue_le: d(2024, 1, 1),
            valide_jusqu_au: Some(d(2027, 1, 1)),
            expiree: false,
        };
        assert_eq!(phrase_habilitation(&h), "Valable jusqu'au 01/01/2027");
        assert_eq!(ton_habilitation(&h), TonEtat::Ok);
        h.expiree = true;
        assert_eq!(phrase_habilitation(&h), "Expirée depuis le 01/01/2027");
        assert_eq!(ton_habilitation(&h), TonEtat::Mal);
        h.valide_jusqu_au = None;
        assert_eq!(phrase_habilitation(&h), "Sans date d'expiration");
        assert_eq!(
            libelle_habilitation("sst"),
            "Sauveteur secouriste du travail"
        );
        assert_eq!(libelle_habilitation("zz"), "Autre habilitation");
    }

    #[test]
    fn epi_et_accidents_sans_donnee_medicale() {
        let e = EpiDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            categorie: "gants".into(),
            remis_le: d(2026, 1, 5),
            a_renouveler_le: Some(d(2026, 12, 1)),
            a_renouveler: true,
        };
        assert_eq!(
            phrase_epi(&e),
            "remis le 05/01/2026 · à renouveler depuis le 01/12/2026"
        );
        let a = AccidentServiceDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            survenu_le: d(2026, 12, 3),
            lieu: "trajet".into(),
            categorie: "chute".into(),
            transmis_collectivite_le: None,
        };
        assert_eq!(phrase_accident(&a), "Chute sur le trajet le 03/12/2026");
        assert_eq!(
            phrase_transmission(&a),
            "Pas encore transmis à la collectivité"
        );
        let a = AccidentServiceDto {
            transmis_collectivite_le: Some(d(2026, 12, 4)),
            ..a
        };
        assert_eq!(
            phrase_transmission(&a),
            "Transmis à la collectivité le 04/12/2026"
        );
    }

    #[test]
    fn fenetre_et_export() {
        assert_eq!(fenetre_expiration(d(2026, 12, 17)), d(2027, 3, 17));
        assert_eq!(
            phrase_export(0),
            "Aucune absence à transmettre pour ce mois."
        );
        assert_eq!(phrase_export(3), "3 absences à transmettre.");
    }
}
