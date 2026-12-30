//! Socle 50 (premier degré), lot E50-0 : règles pures du profil d'école et des niveaux d'une classe.
//! Aucune base ici : ce que la base ne sait pas dire (format d'UAI, compatibilité niveau/école) se teste sans elle.

use std::fmt;

/// Type d'école (docs/socles/50_PREMIER_DEGRE.md §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeEcole {
    Maternelle,
    Elementaire,
    Primaire,
}

impl TypeEcole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Maternelle => "maternelle",
            Self::Elementaire => "elementaire",
            Self::Primaire => "primaire",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "maternelle" => Some(Self::Maternelle),
            "elementaire" => Some(Self::Elementaire),
            "primaire" => Some(Self::Primaire),
            _ => None,
        }
    }

    /// Un niveau (code ENT) est-il accueilli par ce type d'école ?
    pub fn accueille(self, niveau: &str) -> bool {
        match (self, rang_niveau(niveau)) {
            (_, None) => false,
            (Self::Maternelle, Some(r)) => r <= 2,
            (Self::Elementaire, Some(r)) => r >= 3,
            (Self::Primaire, Some(_)) => true,
        }
    }
}

impl fmt::Display for TypeEcole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Rang d'un niveau du premier degré : PS 0, MS 1, GS 2, CP 3, CE1 4, CE2 5, CM1 6, CM2 7.
/// Insensible à la casse et aux séparateurs (« ce1 », « CE-1 », « CE 1 »).
pub fn rang_niveau(code: &str) -> Option<u8> {
    let c: String = code
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    match c.as_str() {
        "PS" | "TPS" => Some(0),
        "MS" => Some(1),
        "GS" => Some(2),
        "CP" => Some(3),
        "CE1" => Some(4),
        "CE2" => Some(5),
        "CM1" => Some(6),
        "CM2" => Some(7),
        _ => None,
    }
}

/// Niveau du collège, du lycée ou du supérieur (6E, 3e, 2NDE, 1RE, TLE, CAP, BTS…). Un libellé propre à l'école (« CP-CE1 »,
/// « ULIS ») n'en est pas un : dans le doute, une classe d'école reste proposée aux écrans de l'école.
pub fn niveau_second_degre(code: &str) -> bool {
    let c: String = code
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    rang_niveau(&c).is_none()
        && (c.starts_with(|x: char| x.is_ascii_digit() || x == 'T')
            || ["CAP", "BTS", "BAC", "CPGE", "SECONDE", "PREMIERE"]
                .iter()
                .any(|p| c.starts_with(p)))
}

/// Cycle d'un niveau du premier degré : 1 (PS-GS), 2 (CP-CE2), 3 (CM1-CM2).
pub fn cycle_niveau(code: &str) -> Option<u8> {
    rang_niveau(code).map(|r| match r {
        0..=2 => 1,
        3..=5 => 2,
        _ => 3,
    })
}

/// UAI : sept chiffres et une lettre majuscule.
pub fn uai_valide(uai: &str) -> bool {
    let b = uai.as_bytes();
    b.len() == 8 && b[..7].iter().all(u8::is_ascii_digit) && b[7].is_ascii_uppercase()
}

/// Nombre maximal de niveaux d'une classe.
pub const NIVEAUX_MAX_PAR_CLASSE: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusNiveaux {
    Vide,
    Trop(usize),
    Inconnu(String),
    Doublon(String),
    Incompatible(String),
}

impl fmt::Display for RefusNiveaux {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vide => f.write_str("une classe a au moins un niveau"),
            Self::Trop(_) => f.write_str("une classe a trois niveaux au plus"),
            Self::Inconnu(_) => f.write_str("niveau inconnu du premier degré"),
            Self::Doublon(_) => f.write_str("niveau répété"),
            Self::Incompatible(_) => f.write_str("niveau non accueilli par ce type d'école"),
        }
    }
}

/// Valide l'ensemble des niveaux d'une classe : de 1 à 3, du premier degré, sans doublon, accueillis par l'école.
pub fn valider_niveaux(type_ecole: TypeEcole, codes: &[&str]) -> Result<(), RefusNiveaux> {
    if codes.is_empty() {
        return Err(RefusNiveaux::Vide);
    }
    if codes.len() > NIVEAUX_MAX_PAR_CLASSE {
        return Err(RefusNiveaux::Trop(codes.len()));
    }
    let mut vus: Vec<u8> = Vec::new();
    for c in codes {
        let Some(r) = rang_niveau(c) else {
            return Err(RefusNiveaux::Inconnu((*c).to_string()));
        };
        if vus.contains(&r) {
            return Err(RefusNiveaux::Doublon((*c).to_string()));
        }
        vus.push(r);
        if !type_ecole.accueille(c) {
            return Err(RefusNiveaux::Incompatible((*c).to_string()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_second_degre_se_reconnait_sans_ecarter_les_libelles_d_ecole() {
        for n in ["6E", "3ème", "2NDE", "1RE", "TLE", "TG", "CAP1", "BTS 2"] {
            assert!(niveau_second_degre(n), "{n}");
        }
        for n in [
            "PS",
            "TPS",
            "GS",
            "CP",
            "CM2",
            "CP-CE1",
            "ULIS",
            "Maternelle",
        ] {
            assert!(!niveau_second_degre(n), "{n}");
        }
    }

    #[test]
    fn rangs_et_cycles() {
        assert_eq!(rang_niveau("ce-1"), Some(4));
        assert_eq!(rang_niveau(" CM2 "), Some(7));
        assert_eq!(rang_niveau("6EME"), None);
        assert_eq!(cycle_niveau("GS"), Some(1));
        assert_eq!(cycle_niveau("CE2"), Some(2));
        assert_eq!(cycle_niveau("CM1"), Some(3));
    }

    #[test]
    fn uai() {
        assert!(uai_valide("0761234A"));
        assert!(!uai_valide("0761234a"));
        assert!(!uai_valide("076123A"));
        assert!(!uai_valide("07612345"));
    }

    #[test]
    fn niveaux_d_une_classe() {
        use TypeEcole::*;
        assert!(valider_niveaux(Elementaire, &["CE1", "CE2"]).is_ok());
        assert!(valider_niveaux(Maternelle, &["PS", "MS", "GS"]).is_ok());
        assert_eq!(valider_niveaux(Primaire, &[]), Err(RefusNiveaux::Vide));
        assert_eq!(
            valider_niveaux(Primaire, &["PS", "MS", "GS", "CP"]),
            Err(RefusNiveaux::Trop(4))
        );
        assert!(matches!(
            valider_niveaux(Maternelle, &["GS", "CP"]),
            Err(RefusNiveaux::Incompatible(_))
        ));
        assert!(matches!(
            valider_niveaux(Elementaire, &["MS"]),
            Err(RefusNiveaux::Incompatible(_))
        ));
        assert!(matches!(
            valider_niveaux(Primaire, &["CP", "cp"]),
            Err(RefusNiveaux::Doublon(_))
        ));
        assert!(matches!(
            valider_niveaux(Primaire, &["5EME"]),
            Err(RefusNiveaux::Inconnu(_))
        ));
    }
}
