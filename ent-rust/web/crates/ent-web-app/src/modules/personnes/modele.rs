//! Logique pure de la fiche d'une personne (identité, coordonnées, fusion).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_types::dossier::{FusionDto, IdentiteBody, PersonneDto, VersionIdentiteDto};
use uuid::Uuid;

/// « M. Jean DUPONT ».
pub fn nom_complet(p: &PersonneDto) -> String {
    [
        p.civilite.clone().unwrap_or_default(),
        p.prenom.clone().unwrap_or_default(),
        p.nom.to_uppercase(),
    ]
    .iter()
    .map(|s| s.trim())
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

pub fn nb_liens(n: i64) -> String {
    match n {
        0 => "aucun élève lié".into(),
        1 => "1 élève lié".into(),
        n => format!("{n} élèves liés"),
    }
}

fn non_vide(s: &str) -> Option<String> {
    let v = s.trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// Corps d'une correction ou d'un changement d'identité : motif obligatoire (3 à 500 caractères).
pub fn identite(
    nom: &str,
    prenom: &str,
    civilite: &str,
    nature: &str,
    effet_du: &str,
    motif: &str,
) -> Result<IdentiteBody, String> {
    let Some(nom) = non_vide(nom) else {
        return Err("Le nom est obligatoire.".into());
    };
    let motif = motif.trim();
    if !(3..=500).contains(&motif.chars().count()) {
        return Err("Indiquez le motif (3 à 500 caractères).".into());
    }
    let effet_du = match non_vide(effet_du) {
        None => None,
        Some(d) => Some(
            NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                .map_err(|_| "Date d'effet invalide.".to_string())?,
        ),
    };
    Ok(IdentiteBody {
        nom,
        prenom: non_vide(prenom),
        civilite: non_vide(civilite),
        nature: nature.to_string(),
        effet_du,
        motif: motif.to_string(),
    })
}

/// Une ligne de l'historique d'identité.
pub fn ligne_version(v: &VersionIdentiteDto) -> String {
    let nature = match v.nature.as_str() {
        "correction" => "Correction",
        "changement" => "Changement",
        autre => autre,
    };
    let nom = if v.masquee {
        "identité réservée".to_string()
    } else {
        [v.prenom.clone(), v.nom.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        "{nature} à compter du {} : {nom}",
        v.effet_du.format("%d/%m/%Y")
    )
}

pub fn libelle_type_coordonnee(t: &str) -> &str {
    match t {
        "email" => "E-mail",
        "mobile" => "Portable",
        "fixe" => "Téléphone fixe",
        "professionnel" => "Téléphone professionnel",
        "adresse" => "Adresse postale",
        autre => autre,
    }
}

/// Fusions où cette personne figure, les plus récentes d'abord.
pub fn fusions_de(liste: &[FusionDto], personne: Uuid) -> Vec<FusionDto> {
    let mut v: Vec<FusionDto> = liste
        .iter()
        .filter(|f| f.source_id == personne || f.cible_id == personne)
        .cloned()
        .collect();
    v.sort_by_key(|f| std::cmp::Reverse(f.fusionne_le));
    v
}

/// Encore annulable : pas déjà annulée et moins de 30 jours (le serveur tranche).
pub fn annulable(f: &FusionDto, maintenant: DateTime<Utc>) -> bool {
    f.annule_le.is_none() && maintenant - f.fusionne_le <= Duration::days(30)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identite_exige_nom_et_motif() {
        assert!(identite("", "A", "", "correction", "", "faute").is_err());
        assert!(identite("Durand", "A", "", "correction", "", "ab").is_err());
        let b = identite(" Durand ", "", "Mme", "changement", "2026-01-02", "mariage").unwrap();
        assert_eq!(b.nom, "Durand");
        assert_eq!(b.prenom, None);
        assert_eq!(b.effet_du, NaiveDate::from_ymd_opt(2026, 1, 2));
    }

    #[test]
    fn annulation_limitee_a_trente_jours() {
        let maintenant = Utc::now();
        let mut f = FusionDto {
            id: Uuid::nil(),
            source_id: Uuid::nil(),
            cible_id: Uuid::nil(),
            motif: "doublon".into(),
            fusionne_le: maintenant - Duration::days(29),
            annule_le: None,
        };
        assert!(annulable(&f, maintenant));
        f.fusionne_le = maintenant - Duration::days(31);
        assert!(!annulable(&f, maintenant));
        f.fusionne_le = maintenant;
        f.annule_le = Some(maintenant);
        assert!(!annulable(&f, maintenant));
    }
}
