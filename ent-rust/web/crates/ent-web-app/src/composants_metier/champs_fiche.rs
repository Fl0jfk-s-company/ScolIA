//! Champs de la fiche d'un élève proposables à modification (catalogue E5) : libellés et valeurs lisibles,
//! partagés entre l'écran du secrétariat et celui de la famille (un module ne dépend pas d'un autre).

use serde_json::Value;

/// Libellé d'un champ du catalogue des propositions (le code brut est repris si le champ est inconnu).
pub fn libelle_champ(code: &str) -> String {
    match code {
        "nom_naissance" => "Nom de naissance",
        "nom_usage" => "Nom d'usage",
        "prenoms" => "Prénoms",
        "prenom_usage" => "Prénom d'usage",
        "sexe" => "Mention de sexe",
        "date_naissance" => "Date de naissance",
        "naissance_commune" => "Commune de naissance",
        "naissance_commune_cog" => "Code de la commune de naissance",
        "naissance_pays_cog" => "Pays de naissance",
        "naissance_lieu_etranger" => "Lieu de naissance à l'étranger",
        "ine" => "INE",
        "siecle_eleve" => "Identifiant élève SIECLE",
        "onde" => "Identifiant ONDE",
        "photo" => "Photo d'identité",
        "email_eleve" => "Adresse e-mail de l'élève",
        "mobile_eleve" => "Numéro de mobile de l'élève",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Valeur JSON d'un champ, lisible : texte, liste de prénoms, dates `AAAA-MM-JJ` en français,
/// `null` = « (aucune valeur) ».
pub fn valeur_affichee(champ: &str, v: &Value) -> String {
    match v {
        Value::Null => "(aucune valeur)".to_string(),
        Value::String(s) if champ == "date_naissance" => date_iso_fr(s),
        Value::String(s) if champ == "sexe" => match s.as_str() {
            "M" => "Masculin".to_string(),
            "F" => "Féminin".to_string(),
            autre => autre.to_string(),
        },
        Value::String(s) if s.trim().is_empty() => "(vide)".to_string(),
        Value::String(s) => s.clone(),
        Value::Array(l) => l
            .iter()
            .map(|x| valeur_affichee(champ, x))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Bool(true) => "Oui".to_string(),
        Value::Bool(false) => "Non".to_string(),
        autre => autre.to_string(),
    }
}

/// `2012-03-14` → `14/03/2012` ; tout autre texte est repris tel quel.
pub fn date_iso_fr(s: &str) -> String {
    let p: Vec<&str> = s.split('-').collect();
    match p.as_slice() {
        [a, m, j] if a.len() == 4 && m.len() == 2 && j.len() == 2 => format!("{j}/{m}/{a}"),
        _ => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn valeurs_lisibles() {
        assert_eq!(
            valeur_affichee("date_naissance", &json!("2012-03-14")),
            "14/03/2012"
        );
        assert_eq!(valeur_affichee("sexe", &json!("F")), "Féminin");
        assert_eq!(
            valeur_affichee("prenoms", &json!(["Léa", "Rose"])),
            "Léa, Rose"
        );
        assert_eq!(
            valeur_affichee("nom_usage", &Value::Null),
            "(aucune valeur)"
        );
        assert_eq!(valeur_affichee("nom_usage", &json!("  ")), "(vide)");
        assert_eq!(date_iso_fr("pas une date"), "pas une date");
        assert_eq!(libelle_champ("ine"), "INE");
        assert_eq!(libelle_champ("zzz"), "zzz");
    }
}
