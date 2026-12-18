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

pub const HABILITATIONS: [&str; 8] = [
    "electrique",
    "caces",
    "sst",
    "incendie",
    "hygiene_alimentaire",
    "travail_en_hauteur",
    "produits_chimiques",
    "autre",
];
pub const EPIS: [&str; 8] = [
    "chaussures",
    "gants",
    "casque",
    "vetement",
    "protection_auditive",
    "lunettes",
    "masque",
    "autre",
];
pub const LIEUX: [&str; 3] = ["etablissement", "trajet", "exterieur"];
pub const CATEGORIES_ACCIDENT: [&str; 6] = [
    "chute",
    "manutention",
    "outil",
    "circulation",
    "produit",
    "autre",
];

/// Options `(code, libellé)` d'une liste de codes.
pub fn options_de(codes: &[&str], libelle: fn(&str) -> &'static str) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir…".to_string())];
    v.extend(
        codes
            .iter()
            .map(|c| (c.to_string(), libelle(c).to_string())),
    );
    v
}

fn date_facultative(saisie: &str) -> Result<Option<NaiveDate>, String> {
    let t = saisie.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Date invalide.".to_string())
}

fn date_requise(saisie: &str, nom: &str) -> Result<NaiveDate, String> {
    date_facultative(saisie)?.ok_or_else(|| format!("{nom} : date à renseigner."))
}

fn code_dans(saisie: &str, codes: &[&str], nom: &str) -> Result<String, String> {
    let t = saisie.trim();
    if codes.contains(&t) {
        Ok(t.to_string())
    } else {
        Err(format!("{nom} : à choisir dans la liste."))
    }
}

fn agent_choisi(saisie: &str) -> Result<uuid::Uuid, String> {
    uuid::Uuid::parse_str(saisie.trim()).map_err(|_| "Choisissez la personne.".to_string())
}

/// Habilitation à déclarer : (agent, type, obtenue le, valable jusqu'au).
pub fn composer_habilitation(
    agent: &str,
    type_h: &str,
    obtenue: &str,
    jusqu_au: &str,
) -> Result<(uuid::Uuid, String, NaiveDate, Option<NaiveDate>), String> {
    let a = agent_choisi(agent)?;
    let t = code_dans(type_h, &HABILITATIONS, "Habilitation")?;
    let o = date_requise(obtenue, "Obtenue le")?;
    let j = date_facultative(jusqu_au)?;
    if j.is_some_and(|j| j < o) {
        return Err("La validité ne peut pas finir avant l'obtention.".to_string());
    }
    Ok((a, t, o, j))
}

/// Équipement remis : (agent, catégorie, remis le, à renouveler le).
pub fn composer_epi(
    agent: &str,
    categorie: &str,
    remis: &str,
    renouveler: &str,
) -> Result<(uuid::Uuid, String, NaiveDate, Option<NaiveDate>), String> {
    let a = agent_choisi(agent)?;
    let c = code_dans(categorie, &EPIS, "Équipement")?;
    let r = date_requise(remis, "Remis le")?;
    let n = date_facultative(renouveler)?;
    if n.is_some_and(|n| n < r) {
        return Err("Le renouvellement ne peut pas précéder la remise.".to_string());
    }
    Ok((a, c, r, n))
}

/// Accident de service : (agent, survenu le, lieu, catégorie). Le fait seulement, aucune description.
pub fn composer_accident(
    agent: &str,
    survenu: &str,
    lieu: &str,
    categorie: &str,
    aujourdhui: NaiveDate,
) -> Result<(uuid::Uuid, NaiveDate, String, String), String> {
    let a = agent_choisi(agent)?;
    let d = date_requise(survenu, "Survenu le")?;
    if d > aujourdhui {
        return Err("Un accident ne peut pas survenir dans le futur.".to_string());
    }
    let l = code_dans(lieu, &LIEUX, "Lieu")?;
    let c = code_dans(categorie, &CATEGORIES_ACCIDENT, "Catégorie")?;
    Ok((a, d, l, c))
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
    #[test]
    fn composition_des_declarations() {
        let a = Uuid::from_u128(7).to_string();
        let h = composer_habilitation(&a, "sst", "2025-01-10", "").unwrap();
        assert_eq!((h.1.as_str(), h.2, h.3), ("sst", d(2025, 1, 10), None));
        assert!(composer_habilitation("", "sst", "2025-01-10", "").is_err());
        assert!(composer_habilitation(&a, "zz", "2025-01-10", "").is_err());
        assert!(composer_habilitation(&a, "sst", "2025-01-10", "2024-01-01").is_err());
        assert!(composer_habilitation(&a, "sst", "", "").is_err());
        assert!(composer_habilitation(&a, "sst", "10/01/2025", "").is_err());
        assert!(composer_epi(&a, "gants", "2025-02-01", "2026-02-01").is_ok());
        assert!(composer_epi(&a, "gants", "2025-02-01", "2025-01-01").is_err());
        let j = d(2025, 3, 1);
        assert!(composer_accident(&a, "2025-03-01", "trajet", "chute", j).is_ok());
        assert!(composer_accident(&a, "2025-03-02", "trajet", "chute", j).is_err());
        assert!(composer_accident(&a, "2025-03-01", "ailleurs", "chute", j).is_err());
        assert_eq!(options_de(&LIEUX, libelle_lieu).len(), 4);
    }
}
