//! Socle 42, lot V4b (VOY-197) : numéros d'urgence du pays de la destination, pour l'encadrant (fiche hors ligne et
//! récapitulatif santé). **Référentiel pur** : aucune table, aucune donnée de santé. Les numéros sont ceux publiés par
//! les États ; la liste est volontairement courte (destinations courantes) et un pays absent garde la note
//! « complétez les numéros du pays ». Toujours à vérifier avant le départ (le référentiel n'engage pas l'établissement).

use serde::Serialize;

/// Numéros d'urgence d'un pays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NumerosPays {
    pub pays: &'static str,
    /// Numéro général à composer en premier.
    pub general: &'static str,
    /// Numéros par service (libellé, numéro), quand le pays distingue les services.
    pub services: &'static [(&'static str, &'static str)],
}

pub const NOTE_A_VERIFIER: &str = "Numéros publics du pays, à vérifier avant le départ.";

/// Pays où le 112 est le numéro général d'urgence (Union européenne et espace économique européen, Suisse).
const PAYS_112: &[&str] = &[
    "Allemagne",
    "Autriche",
    "Belgique",
    "Bulgarie",
    "Chypre",
    "Croatie",
    "Danemark",
    "Espagne",
    "Estonie",
    "Finlande",
    "France",
    "Grèce",
    "Hongrie",
    "Irlande",
    "Islande",
    "Italie",
    "Lettonie",
    "Liechtenstein",
    "Lituanie",
    "Luxembourg",
    "Malte",
    "Norvège",
    "Pays-Bas",
    "Pologne",
    "Portugal",
    "Roumanie",
    "Slovaquie",
    "Slovénie",
    "Suède",
    "Tchéquie",
];

const SPECIFIQUES: &[NumerosPays] = &[
    NumerosPays {
        pays: "Suisse",
        general: "112",
        services: &[("police", "117"), ("pompiers", "118"), ("ambulance", "144")],
    },
    NumerosPays {
        pays: "Royaume-Uni",
        general: "999",
        services: &[("urgences", "999"), ("urgences (aussi)", "112")],
    },
    NumerosPays {
        pays: "États-Unis",
        general: "911",
        services: &[],
    },
    NumerosPays {
        pays: "Canada",
        general: "911",
        services: &[],
    },
    NumerosPays {
        pays: "Maroc",
        general: "15",
        services: &[
            ("police", "19"),
            ("gendarmerie", "177"),
            ("protection civile et ambulance", "15"),
        ],
    },
    NumerosPays {
        pays: "Tunisie",
        general: "190",
        services: &[
            ("SAMU", "190"),
            ("police", "197"),
            ("garde nationale", "198"),
            ("protection civile", "198"),
        ],
    },
];

const FRANCE_112: NumerosPays = NumerosPays {
    pays: "",
    general: "112",
    services: &[],
};

/// Casse, accents, tirets et apostrophes neutralisés : « Etats-Unis », « états unis », « ROYAUME UNI » se reconnaissent.
fn cle(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '-' | '\'' | '’' | '_' => ' ',
            c => c,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Numéros du pays, ou `None` si le pays n'est pas au référentiel (la note « complétez » reste alors affichée).
pub fn numeros(pays: &str) -> Option<NumerosPays> {
    let k = cle(pays);
    if k.is_empty() {
        return None;
    }
    // Alias courants.
    let k = match k.as_str() {
        "republique tcheque" => "tchequie".to_string(),
        "etats unis d amerique" | "usa" | "etats unis" => "etats unis".to_string(),
        "grande bretagne" | "angleterre" | "ecosse" | "uk" | "royaume uni" => {
            "royaume uni".to_string()
        }
        "hollande" => "pays bas".to_string(),
        _ => k,
    };
    if let Some(n) = SPECIFIQUES.iter().find(|n| cle(n.pays) == k) {
        return Some(n.clone());
    }
    PAYS_112.iter().find(|p| cle(p) == k).map(|p| NumerosPays {
        pays: p,
        ..FRANCE_112
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pays_en_112_et_pays_specifiques() {
        assert_eq!(numeros("Espagne").unwrap().general, "112");
        assert_eq!(numeros("  espagne ").unwrap().pays, "Espagne");
        assert_eq!(numeros("Pays-Bas").unwrap().general, "112");
        assert_eq!(numeros("republique tcheque").unwrap().pays, "Tchéquie");
        assert_eq!(numeros("Royaume-Uni").unwrap().general, "999");
        assert_eq!(numeros("Grande-Bretagne").unwrap().pays, "Royaume-Uni");
        assert_eq!(numeros("Etats-Unis").unwrap().general, "911");
        assert_eq!(numeros("Suisse").unwrap().services.len(), 3);
        // Au Maroc, le 112 n'est pas le numéro d'urgence : ne jamais le laisser croire.
        let m = numeros("Maroc").unwrap();
        assert_eq!(m.general, "15");
        assert!(m.services.iter().all(|(_, n)| *n != "112"));
    }

    #[test]
    fn pays_inconnu_ou_vide_sans_numero_invente() {
        assert_eq!(numeros("Atlantide"), None);
        assert_eq!(numeros(""), None);
        assert_eq!(numeros("   "), None);
    }

    #[test]
    fn aucun_pays_en_double() {
        let mut vus = std::collections::HashSet::new();
        for p in PAYS_112
            .iter()
            .copied()
            .chain(SPECIFIQUES.iter().map(|n| n.pays))
        {
            assert!(vus.insert(cle(p)), "doublon : {p}");
        }
    }
}
