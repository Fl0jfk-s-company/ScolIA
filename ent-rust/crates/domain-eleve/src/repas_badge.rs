//! Socle 40 (restauration), lot R2 — badges de restauration (`docs/socles/40_RESTAURATION.md` §10.1).
//!
//! Un badge est un identifiant **aléatoire** propre à la restauration : ni l'INE ni le numéro d'élève. Il est
//! affiché en clair une seule fois, à l'émission ; ensuite seule son **empreinte** est stockée et on n'en montre
//! que les 4 derniers caractères (R-RS13). Règles pures.

use serde::{Deserialize, Serialize};

/// Alphabet de Crockford (sans I, L, O, U) : lisible à l'oral et sur une carte imprimée.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Nombre de caractères d'un code de badge (16 × 5 bits = 80 bits d'aléa).
pub const LONGUEUR_CODE_BADGE: usize = 16;

/// Code de badge à partir de 10 octets aléatoires fournis par l'appelant (la source d'aléa reste à la base ou au
/// système : ce module n'en tire aucun).
pub fn code_badge_depuis_octets(octets: [u8; 10]) -> String {
    let mut bits: u128 = 0;
    for o in octets {
        bits = (bits << 8) | u128::from(o);
    }
    (0..LONGUEUR_CODE_BADGE)
        .map(|i| {
            let decalage = 80 - 5 * (i + 1);
            ALPHABET[((bits >> decalage) & 0x1f) as usize] as char
        })
        .collect()
}

/// Forme canonique d'un code lu au lecteur ou saisi : sans blancs ni tirets, en majuscules. `None` si ce n'est
/// pas un code de badge (mauvaise longueur ou caractère hors alphabet).
pub fn normaliser_code_badge(saisi: &str) -> Option<String> {
    let s: String = saisi
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_uppercase();
    (s.chars().count() == LONGUEUR_CODE_BADGE && s.bytes().all(|b| ALPHABET.contains(&b)))
        .then_some(s)
}

/// Les 4 derniers caractères, seuls montrés après l'émission (R-RS13).
pub fn fin_affichee_badge(code: &str) -> String {
    let c: Vec<char> = code.chars().collect();
    c[c.len().saturating_sub(4)..].iter().collect()
}

/// Cause (codée) de la fin d'un badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CauseFinBadge {
    Perdu,
    Remplace,
    Depart,
    Autre,
}

impl CauseFinBadge {
    pub const TOUTES: [CauseFinBadge; 4] = [Self::Perdu, Self::Remplace, Self::Depart, Self::Autre];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Perdu => "perdu",
            Self::Remplace => "remplace",
            Self::Depart => "depart",
            Self::Autre => "autre",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|c| c.as_str() == s.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_code_a_seize_caracteres_de_l_alphabet() {
        let c = code_badge_depuis_octets([0xff; 10]);
        assert_eq!(c.len(), LONGUEUR_CODE_BADGE);
        assert_eq!(c, "ZZZZZZZZZZZZZZZZ");
        assert_eq!(code_badge_depuis_octets([0; 10]), "0000000000000000");
        assert_eq!(normaliser_code_badge(&c), Some(c));
    }

    #[test]
    fn des_octets_differents_donnent_des_codes_differents() {
        let mut vus = std::collections::HashSet::new();
        for i in 0..=255u8 {
            let mut o = [7u8; 10];
            o[9] = i;
            assert!(vus.insert(code_badge_depuis_octets(o)));
        }
    }

    #[test]
    fn la_lecture_tolere_blancs_tirets_et_minuscules_mais_pas_le_reste() {
        let c = code_badge_depuis_octets([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        let saisie = format!(
            "{}-{} {}-{}",
            &c[0..4],
            &c[4..8],
            c[8..12].to_lowercase(),
            &c[12..16]
        );
        assert_eq!(normaliser_code_badge(&saisie), Some(c.clone()));
        assert_eq!(normaliser_code_badge("1234"), None);
        assert_eq!(
            normaliser_code_badge(&format!("{}U", &c[..15])),
            None,
            "U hors alphabet"
        );
        assert_eq!(normaliser_code_badge(&format!("{c}0")), None, "trop long");
    }

    #[test]
    fn seuls_quatre_caracteres_sont_affiches() {
        assert_eq!(fin_affichee_badge("ABCDEFGH12345678"), "5678");
    }

    #[test]
    fn causes_codees() {
        for c in CauseFinBadge::TOUTES {
            assert_eq!(CauseFinBadge::parse(c.as_str()), Some(c));
        }
        assert_eq!(CauseFinBadge::parse("il l'a perdu"), None);
    }
}
