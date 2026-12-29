//! Libellés et saisies des écrans du financement CFA (pur, testé).

pub fn libelle_rang(rang: i16) -> &'static str {
    match rang {
        0 => "Avoir",
        1 => "1re échéance",
        2 => "2e échéance",
        3 => "3e échéance",
        4 => "Solde",
        _ => "Participation de l'employeur",
    }
}

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "reglee" => "Réglée",
        "rejetee" => "Rejetée par l'OPCO",
        "partielle" => "Partiellement réglée",
        "avoir" => "Avoir",
        _ => "En attente de règlement",
    }
}

pub fn heures(minutes: i64) -> String {
    format!("{} h {:02}", minutes / 60, minutes % 60)
}

/// Quatre pourcentages « 40 30 20 10 » (espaces ou barres) dont la somme vaut 100.
pub fn pourcentages(saisie: &str) -> Result<[i16; 4], String> {
    let v: Vec<i16> = saisie
        .split(|c: char| !c.is_ascii_digit())
        .filter(|m| !m.is_empty())
        .filter_map(|m| m.parse().ok())
        .collect();
    match <[i16; 4]>::try_from(v) {
        Ok(p) if p.iter().map(|x| i32::from(*x)).sum::<i32>() == 100 => Ok(p),
        _ => Err("Quatre pourcentages totalisant 100, par exemple 40 30 20 10.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_des_pourcentages() {
        assert_eq!(pourcentages("40/30/20/10"), Ok([40, 30, 20, 10]));
        assert!(pourcentages("40 30 20").is_err());
        assert!(pourcentages("50 30 20 10").is_err());
    }

    #[test]
    fn heures_lisibles() {
        assert_eq!(heures(425), "7 h 05");
    }
}
