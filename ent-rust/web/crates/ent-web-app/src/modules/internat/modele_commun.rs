//! Aides d'écran de l'internat reprises de l'ancien modèle (socle 41) : libellés de lit, emplacement, nom de ligne.

/// Erreur de saisie : (identifiant du champ, message).
pub type ErreurChamp = (String, String);

/// Nom affiché d'une ligne : jamais le nom d'un élève protégé (le serveur ne l'envoie pas).
pub fn nom_ligne(prenom: &Option<String>, nom: &Option<String>, protege: bool) -> String {
    if protege {
        return "Élève protégé (nom masqué)".to_string();
    }
    match (prenom, nom) {
        (Some(p), Some(n)) => format!("{p} {n}"),
        (None, Some(n)) => n.clone(),
        (Some(p), None) => p.clone(),
        (None, None) => "Élève".to_string(),
    }
}

/// Emplacement : « Chambre 12 · lit 2 ».
pub fn emplacement(chambre: &Option<String>, lit: Option<i16>) -> String {
    match (chambre, lit) {
        (Some(c), Some(l)) => format!("Chambre {c} · lit {l}"),
        (Some(c), None) => format!("Chambre {c}"),
        (None, _) => "Sans chambre".to_string(),
    }
}

pub fn libelle_public(code: Option<&str>) -> &'static str {
    match code {
        Some("filles") => "Filles",
        Some("garcons") => "Garçons",
        Some("commun") => "Parties communes",
        _ => "Public non précisé",
    }
}

pub fn libelle_etat_lit(code: &str) -> &'static str {
    match code {
        "libre" => "libre",
        "occupe" => "occupé",
        "neutralise" => "neutralisé",
        _ => "inconnu",
    }
}
