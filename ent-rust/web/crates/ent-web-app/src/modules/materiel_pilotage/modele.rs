//! Libellés du pilotage du matériel. Aucune règle métier : le serveur décide.

pub const GENRES: [(&str, &str); 2] = [("livre", "Livre"), ("revue", "Revue ou journal")];

pub fn urgence(code: &str) -> &'static str {
    match code {
        "haute" => "Urgence haute",
        "normale" => "Urgence normale",
        _ => "Urgence basse",
    }
}

pub fn objet_consultation(code: &str) -> &'static str {
    match code {
        "donnees_personne" => "Données d'une personne consultées",
        "cles_tableau" => "Détenteurs de clés consultés",
        "dgi" => "Registre des dangers graves consulté",
        _ => "Purge exécutée",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles() {
        assert_eq!(urgence("haute"), "Urgence haute");
        assert_eq!(objet_consultation("purge"), "Purge exécutée");
    }
}
