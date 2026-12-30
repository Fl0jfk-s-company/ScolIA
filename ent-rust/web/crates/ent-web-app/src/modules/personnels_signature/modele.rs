//! Logique de l'écran « Pouvoirs de signature » (pure, sans Leptos ni réseau, testée en natif) : saisie des natures de
//! documents, des dates et de la formule, libellés des états et des origines. Le serveur reste l'autorité (qui peut
//! déléguer quoi, anti-escalade, intérim limité, fin obligatoire d'une délégation) : l'écran refuse seulement ce qui
//! est manifestement incomplet et dit ce que le serveur renverrait.

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_types::personnels::AgentResumeDto;
use ent_types::personnels_delegations::{
    DelegationObjetDto, DeleguerSignatureBody, HabilitationDto, HabiliterBody,
    OrganiserInterimBody, FORMULE_PAR_DELEGATION,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::noyau::temps::date_longue;

/// Natures de documents au plus par pouvoir (le serveur refuse au-delà).
pub const NATURES_MAX: usize = 40;
/// Longueur maximale de la formule sous la signature.
pub const FORMULE_MAX: usize = 160;

/// Motifs de délégation reconnus par le serveur (valeur, libellé).
pub fn options_motifs() -> Vec<(String, String)> {
    [
        ("autre", "Autre motif"),
        ("absence", "Absence"),
        ("surcharge", "Surcharge de travail"),
        ("organisation", "Organisation du service"),
    ]
    .into_iter()
    .map(|(v, l)| (v.to_string(), l.to_string()))
    .collect()
}

pub fn libelle_objet(objet: &str) -> &'static str {
    match objet {
        "mission" => "Délégation de mission",
        "signature" => "Délégation de signature",
        "interim_direction" => "Intérim de direction",
        _ => "Délégation",
    }
}

pub fn libelle_etat_delegation(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "active" => ("En cours", TonEtat::Ok),
        "a_venir" => ("À venir", TonEtat::Info),
        "expiree" => ("Terminée", TonEtat::Neutre),
        "revoquee" => ("Révoquée", TonEtat::Mal),
        _ => ("État inconnu", TonEtat::Neutre),
    }
}

/// Une délégation peut encore être révoquée tant qu'elle n'est ni terminée ni révoquée.
pub fn revocable(d: &DelegationObjetDto) -> bool {
    matches!(d.etat.as_str(), "active" | "a_venir")
}

pub fn libelle_origine(origine: &str) -> &'static str {
    match origine {
        "fonction" => "Par sa fonction",
        "habilitation" => "Habilitation",
        "delegation" => "Délégation",
        "interim" => "Intérim de direction",
        _ => "Origine inconnue",
    }
}

/// Noms des agents, par identifiant (annuaire : jamais d'identifiant brut à l'écran).
pub fn noms_agents(agents: &[AgentResumeDto]) -> HashMap<Uuid, String> {
    agents
        .iter()
        .map(|a| (a.agent_id, a.nom_affiche.clone()))
        .collect()
}

pub fn nom_agent(noms: &HashMap<Uuid, String>, id: Option<Uuid>) -> String {
    id.and_then(|i| noms.get(&i).cloned())
        .unwrap_or_else(|| "Agent non listé".to_string())
}

/// Agents proposés comme délégataire ou habilité : ceux qui sont en poste (état `actif`).
pub fn options_agents(agents: &[AgentResumeDto]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir une personne…".to_string())];
    v.extend(agents.iter().filter(|a| a.etat == "actif").map(|a| {
        let fonction = a
            .fonction_libelle
            .as_deref()
            .map(|f| format!(" — {f}"))
            .unwrap_or_default();
        (
            a.agent_id.to_string(),
            format!("{}{fonction}", a.nom_affiche),
        )
    }));
    v
}

/// Natures saisies (séparées par des virgules, espaces ou retours à la ligne) : 2 à 60 caractères, minuscules,
/// chiffres et `_`, commençant par une lettre ; `*` est réservé à l'intérim ; dédoublonnées, ordre conservé.
pub fn lire_natures(texte: &str) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = Vec::new();
    for n in texte
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|n| !n.is_empty())
    {
        if n == "*" {
            return Err("« * » (toutes les natures) est réservé à l'intérim de direction.".into());
        }
        let valide = (2..=60).contains(&n.len())
            && n.starts_with(|c: char| c.is_ascii_lowercase())
            && n.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !valide {
            return Err(format!(
                "Nature « {n} » invalide : minuscules, chiffres et _ seulement, en commençant par une lettre."
            ));
        }
        if !v.iter().any(|x| x == n) {
            v.push(n.to_string());
        }
    }
    if v.is_empty() {
        return Err("Indiquez au moins une nature de document.".into());
    }
    if v.len() > NATURES_MAX {
        return Err(format!("Au plus {NATURES_MAX} natures de documents."));
    }
    Ok(v)
}

fn date(texte: &str, nom: &str) -> Result<Option<NaiveDate>, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| format!("{nom} illisible : utilisez le sélecteur de date."))
}

/// Début facultatif (défaut du serveur : aujourd'hui), fin selon `fin_requise`.
pub fn periode(
    du: &str,
    au: &str,
    fin_requise: bool,
) -> Result<(Option<NaiveDate>, Option<NaiveDate>), String> {
    let debut = date(du, "La date de début")?;
    let fin = date(au, "La date de fin")?;
    if fin_requise && fin.is_none() {
        return Err(
            "Indiquez la date de fin : une délégation est toujours limitée dans le temps.".into(),
        );
    }
    if let (Some(d), Some(f)) = (debut, fin) {
        if f < d {
            return Err("La date de fin doit suivre la date de début.".into());
        }
    }
    Ok((debut, fin))
}

/// Formule facultative : vide = signature en son nom propre.
pub fn lire_formule(texte: &str) -> Result<Option<String>, String> {
    let t = texte.trim();
    if t.chars().count() > FORMULE_MAX {
        return Err(format!(
            "La formule ne peut pas dépasser {FORMULE_MAX} caractères."
        ));
    }
    Ok((!t.is_empty()).then(|| t.to_string()))
}

fn personne(choix: &str) -> Result<Uuid, String> {
    Uuid::parse_str(choix.trim()).map_err(|_| "Choisissez la personne concernée.".to_string())
}

/// Saisie commune des trois formulaires.
#[derive(Clone, Debug, Default)]
pub struct SaisiePouvoir {
    pub personne: String,
    pub natures: String,
    pub du: String,
    pub au: String,
    pub motif: String,
    pub formule: String,
}

fn motif(m: &str) -> Option<String> {
    let t = m.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub fn deleguer_signature(s: &SaisiePouvoir) -> Result<DeleguerSignatureBody, String> {
    let delegataire_agent_id = personne(&s.personne)?;
    let documents = lire_natures(&s.natures)?;
    let (du, au) = periode(&s.du, &s.au, true)?;
    Ok(DeleguerSignatureBody {
        delegataire_agent_id,
        documents,
        du,
        au: au.ok_or("Indiquez la date de fin.")?,
        motif_code: motif(&s.motif),
        formule: lire_formule(&s.formule)?,
    })
}

pub fn organiser_interim(s: &SaisiePouvoir) -> Result<OrganiserInterimBody, String> {
    let delegataire_agent_id = personne(&s.personne)?;
    let (du, au) = periode(&s.du, &s.au, true)?;
    Ok(OrganiserInterimBody {
        delegataire_agent_id,
        du,
        au: au.ok_or("Indiquez la date de fin.")?,
        motif_code: motif(&s.motif),
        formule: lire_formule(&s.formule)?,
    })
}

pub fn habiliter(s: &SaisiePouvoir) -> Result<HabiliterBody, String> {
    let agent_id = personne(&s.personne)?;
    let documents = lire_natures(&s.natures)?;
    let (du, au) = periode(&s.du, &s.au, false)?;
    Ok(HabiliterBody {
        agent_id,
        documents,
        du,
        au,
        formule: lire_formule(&s.formule)?,
    })
}

/// « Certificat de scolarité, attestation » : natures lisibles (codes remplacés par des mots).
pub fn phrase_natures(documents: &[String]) -> String {
    if documents.iter().any(|d| d == "*") {
        return "toutes les natures de documents".to_string();
    }
    documents
        .iter()
        .map(|d| match d.as_str() {
            "certificat_scolarite" => "certificat de scolarité".to_string(),
            "attestation_inscription" => "attestation d'inscription".to_string(),
            d => d.replace('_', " "),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Période d'un pouvoir : « depuis le … sans limite » ou « du … au … ».
pub fn phrase_periode(du: NaiveDate, au: Option<NaiveDate>) -> String {
    match au {
        Some(f) => format!(
            "du {} au {}",
            date_longue(du).to_lowercase(),
            date_longue(f).to_lowercase()
        ),
        None => format!("depuis le {}, sans limite", date_longue(du).to_lowercase()),
    }
}

/// Phrase d'un pouvoir, lue par un lecteur d'écran.
pub fn phrase_habilitation(h: &HabilitationDto, nom: &str) -> String {
    let etat = if h.revoquee {
        "retiré"
    } else if h.active {
        "en vigueur"
    } else {
        "hors période"
    };
    format!(
        "{nom} : {}, {}, {} ({}, {etat})",
        phrase_natures(&h.documents),
        phrase_periode(h.du, h.au),
        h.formule
            .as_deref()
            .map(|f| format!("formule « {f} »"))
            .unwrap_or_else(|| "signature en son nom propre".to_string()),
        libelle_origine(&h.origine).to_lowercase()
    )
}

/// Rappel de la formule imprimée sous la signature d'un délégataire.
pub fn formule_par_defaut() -> &'static str {
    FORMULE_PAR_DELEGATION
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> SaisiePouvoir {
        SaisiePouvoir {
            personne: Uuid::from_u128(7).to_string(),
            natures: "certificat_scolarite, attestation_inscription".into(),
            au: "2026-12-20".into(),
            ..Default::default()
        }
    }

    #[test]
    fn les_natures_sont_lues_et_controlees() {
        assert_eq!(
            lire_natures("certificat_scolarite attestation_inscription,certificat_scolarite")
                .unwrap(),
            vec!["certificat_scolarite", "attestation_inscription"]
        );
        assert!(lire_natures("").is_err());
        assert!(lire_natures("Certificat").is_err());
        assert!(lire_natures("a").is_err());
        assert!(lire_natures("1abc").is_err());
        assert!(lire_natures("*").unwrap_err().contains("intérim"));
        let trop: Vec<String> = (0..=NATURES_MAX).map(|i| format!("nature_{i}")).collect();
        assert!(lire_natures(&trop.join(",")).is_err());
    }

    #[test]
    fn une_delegation_a_toujours_une_fin() {
        let mut s = saisie();
        assert!(deleguer_signature(&s).is_ok());
        s.au = String::new();
        assert!(deleguer_signature(&s).unwrap_err().contains("fin"));
        s.au = "2026-12-20".into();
        s.du = "2026-12-25".into();
        assert!(deleguer_signature(&s).unwrap_err().contains("suivre"));
        s.du = String::new();
        s.personne = String::new();
        assert!(deleguer_signature(&s).unwrap_err().contains("personne"));
    }

    #[test]
    fn une_habilitation_peut_etre_permanente() {
        let mut s = saisie();
        s.au = String::new();
        let h = habiliter(&s).unwrap();
        assert_eq!(h.au, None);
        assert_eq!(h.documents.len(), 2);
    }

    #[test]
    fn l_interim_ne_demande_ni_nature_ni_motif() {
        let s = SaisiePouvoir {
            personne: Uuid::from_u128(7).to_string(),
            au: "2026-12-20".into(),
            motif: "absence".into(),
            ..Default::default()
        };
        let i = organiser_interim(&s).unwrap();
        assert_eq!(i.motif_code.as_deref(), Some("absence"));
        assert_eq!(i.formule, None);
    }

    #[test]
    fn la_formule_est_bornee_et_facultative() {
        assert_eq!(lire_formule("  ").unwrap(), None);
        assert_eq!(
            lire_formule(FORMULE_PAR_DELEGATION).unwrap().as_deref(),
            Some(FORMULE_PAR_DELEGATION)
        );
        assert!(lire_formule(&"x".repeat(FORMULE_MAX + 1)).is_err());
    }

    #[test]
    fn seules_les_delegations_vivantes_se_revoquent() {
        let d = |etat: &str| DelegationObjetDto {
            id: Uuid::nil(),
            objet: "signature".into(),
            delegant_agent_id: None,
            delegataire_agent_id: None,
            du: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            au: NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
            motif_code: "autre".into(),
            etat: etat.into(),
            mission_derivee_id: None,
            habilitation_id: None,
        };
        assert!(revocable(&d("active")) && revocable(&d("a_venir")));
        assert!(!revocable(&d("expiree")) && !revocable(&d("revoquee")));
        assert_eq!(libelle_etat_delegation("revoquee").1, TonEtat::Mal);
        assert_eq!(libelle_objet("interim_direction"), "Intérim de direction");
    }

    #[test]
    fn un_pouvoir_se_lit_en_phrase_complete() {
        let h = HabilitationDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            agent_nom: None,
            documents: vec!["certificat_scolarite".into()],
            du: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            au: None,
            origine: "habilitation".into(),
            origine_ref: None,
            formule: Some(FORMULE_PAR_DELEGATION.into()),
            revoquee: false,
            active: true,
        };
        let p = phrase_habilitation(&h, "Mme Martin");
        assert!(p.contains("certificat de scolarité"));
        assert!(p.contains("sans limite"));
        assert!(p.ends_with("(habilitation, en vigueur)"));
        let tout = HabilitationDto {
            documents: vec!["*".into()],
            ..h
        };
        assert!(phrase_natures(&tout.documents).starts_with("toutes"));
    }

    #[test]
    fn les_noms_viennent_de_l_annuaire() {
        let a = AgentResumeDto {
            agent_id: Uuid::from_u128(1),
            nom_affiche: "Mme Martin".into(),
            fonction_code: None,
            fonction_libelle: Some("Secrétaire".into()),
            famille: None,
            etat: "actif".into(),
            email: None,
            user_id: None,
            identite_restreinte: false,
        };
        let parti = AgentResumeDto {
            agent_id: Uuid::from_u128(2),
            nom_affiche: "M. Durand".into(),
            etat: "parti".into(),
            ..a.clone()
        };
        let liste = [a, parti];
        let noms = noms_agents(&liste);
        assert_eq!(nom_agent(&noms, Some(Uuid::from_u128(2))), "M. Durand");
        assert_eq!(
            nom_agent(&noms, Some(Uuid::from_u128(9))),
            "Agent non listé"
        );
        assert_eq!(nom_agent(&noms, None), "Agent non listé");
        // Un agent parti n'est jamais proposé comme délégataire.
        assert_eq!(options_agents(&liste).len(), 2);
    }
}
