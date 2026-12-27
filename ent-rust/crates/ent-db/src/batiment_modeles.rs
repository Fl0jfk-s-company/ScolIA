//! Liste proposée à la première ouverture du suivi du bâtiment. **Les périodicités sont indicatives, à vérifier avec
//! le bureau de contrôle ou la commission de sécurité** ; toutes sont modifiables.

pub struct ModeleControle {
    pub code: &'static str,
    pub famille: &'static str,
    pub libelle: &'static str,
    pub periodicite_mois: Option<i32>,
    pub equipement: Option<&'static str>,
}

const fn m(
    code: &'static str,
    famille: &'static str,
    libelle: &'static str,
    periodicite_mois: Option<i32>,
    equipement: Option<&'static str>,
) -> ModeleControle {
    ModeleControle {
        code,
        famille,
        libelle,
        periodicite_mois,
        equipement,
    }
}

pub const MODELES: &[ModeleControle] = &[
    m("extincteurs", "incendie", "Extincteurs", Some(12), None),
    m(
        "alarme_incendie",
        "incendie",
        "Alarme incendie",
        Some(12),
        None,
    ),
    m("desenfumage", "incendie", "Désenfumage", Some(12), None),
    m(
        "eclairage_securite",
        "incendie",
        "Éclairage de sécurité",
        Some(12),
        None,
    ),
    m(
        "electricite",
        "electricite",
        "Installations électriques",
        Some(12),
        None,
    ),
    m(
        "ascenseur_entretien",
        "ascenseur",
        "Ascenseur : entretien (contrat)",
        Some(12),
        Some("ascenseur"),
    ),
    m(
        "ascenseur_controle",
        "ascenseur",
        "Ascenseur : contrôle technique",
        Some(60),
        Some("ascenseur"),
    ),
    m(
        "chauffage_gaz",
        "gaz_chauffage",
        "Chauffage et gaz",
        Some(12),
        Some("gaz"),
    ),
    m(
        "hottes",
        "cuisine",
        "Hottes de cuisine",
        Some(12),
        Some("cuisine"),
    ),
    m(
        "legionelles",
        "eau",
        "Légionelles (eau chaude)",
        Some(12),
        None,
    ),
    m(
        "equipements_sportifs",
        "aires_sport",
        "Équipements sportifs et aires de jeux",
        Some(12),
        Some("gymnase"),
    ),
    m(
        "commission_securite",
        "commission",
        "Commission de sécurité (d'après le dernier procès-verbal)",
        Some(36),
        None,
    ),
    m(
        "assurance_rc",
        "assurance",
        "Assurance responsabilité civile",
        Some(12),
        None,
    ),
    m(
        "assurance_batiment",
        "assurance",
        "Assurance des bâtiments",
        Some(12),
        None,
    ),
    m(
        "exercice_evacuation",
        "exercice",
        "Exercice d'évacuation (deux par année scolaire)",
        Some(6),
        None,
    ),
    m("exercice_ppms", "exercice", "Exercice PPMS", Some(12), None),
    m(
        "amiante",
        "amiante_radon",
        "Amiante : repérage et suivi",
        None,
        None,
    ),
    m("radon", "amiante_radon", "Radon : mesures", None, None),
    m(
        "securite_internat",
        "commission",
        "Internat : commission de sécurité",
        Some(36),
        Some("internat"),
    ),
];

pub fn modele(code: &str) -> Option<&'static ModeleControle> {
    MODELES.iter().find(|m| m.code == code)
}
