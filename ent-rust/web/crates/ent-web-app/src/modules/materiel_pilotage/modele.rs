//! Libellés du pilotage du matériel. Aucune règle métier : le serveur décide.

use ent_types::materiel_pilotage::ConservationDto;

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
        "prets" => "Détenteurs de prêts consultés",
        "restitutions" => "Matériel à récupérer consulté",
        "casiers" => "Occupants et constats des casiers consultés",
        "pertes" => "Dossiers de perte et de dégradation consultés",
        "reservations" => "Constats de retour des réservations consultés",
        "carnet" => "Carnet de bord des véhicules consulté",
        _ => "Purge exécutée",
    }
}

/// Champs des durées, dans l'ordre de l'écran : (libellé, minimum, maximum, supprime automatiquement).
pub const DUREES: [(&str, i16, i16, bool); 8] = [
    ("Prêts et constats soldés", 6, 120, true),
    ("Prêts ayant donné lieu à facturation", 60, 120, true),
    ("Remises de clés rendues", 6, 120, true),
    ("Casiers libérés", 6, 120, true),
    ("Réservations de matériel passées", 6, 120, true),
    (
        "Conventions de mise à disposition terminées",
        60,
        120,
        false,
    ),
    ("Demandes d'intervention", 36, 120, false),
    ("Registre de sécurité et vérifications", 120, 360, false),
];

pub fn valeurs(d: &ConservationDto) -> [i16; 8] {
    [
        d.prets_mois,
        d.prets_factures_mois,
        d.cles_mois,
        d.casiers_mois,
        d.reservations_mois,
        d.conventions_mois,
        d.interventions_mois,
        d.securite_mois,
    ]
}

/// Contrôle d'écran ; le serveur le refait.
pub fn composer_durees(saisies: &[String; 8]) -> Result<ConservationDto, String> {
    let mut v = [0i16; 8];
    for (i, (libelle, min, max, _)) in DUREES.iter().enumerate() {
        v[i] = saisies[i]
            .trim()
            .parse::<i16>()
            .ok()
            .filter(|n| (*min..=*max).contains(n))
            .ok_or_else(|| format!("{libelle} : un nombre de mois entre {min} et {max}."))?;
    }
    Ok(ConservationDto {
        prets_mois: v[0],
        prets_factures_mois: v[1],
        cles_mois: v[2],
        casiers_mois: v[3],
        reservations_mois: v[4],
        conventions_mois: v[5],
        interventions_mois: v[6],
        securite_mois: v[7],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles() {
        assert_eq!(urgence("haute"), "Urgence haute");
        assert_eq!(objet_consultation("purge"), "Purge exécutée");
        assert_eq!(
            objet_consultation("casiers"),
            "Occupants et constats des casiers consultés"
        );
    }

    #[test]
    fn durees_proposees_admises_et_bornes_refusees() {
        let mut s = valeurs(&ConservationDto::default()).map(|v| v.to_string());
        assert_eq!(composer_durees(&s).unwrap(), ConservationDto::default());
        s[1] = "12".into();
        assert!(composer_durees(&s).unwrap_err().contains("facturation"));
    }
}
