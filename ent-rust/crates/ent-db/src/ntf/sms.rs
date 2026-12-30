//! Socle 8, lot N4 — normalisation GSM et décompte exact des segments d'un SMS (`08_NOTIFICATIONS.md` §9.8, R-N25).
//!
//! Deux fonctions pures, sans base :
//! - [`normaliser_gsm`] : remplace les signes typographiques (guillemets, apostrophe courbe, tirets, points de
//!   suspension, espaces insécables ou fines) par leur équivalent GSM-7 et, **pour le texte du gabarit seulement**,
//!   translittère les lettres latines hors GSM-7 (« ç » → « c »). Jamais de translittération d'un nom propre : une
//!   valeur de variable ne passe que par [`normaliser_signes`].
//! - [`analyser`] : codage (GSM-7 ou UCS-2), nombre d'unités et de segments (160 / 153 en GSM-7, 70 / 67 en UCS-2).
//!
//! Le jeu de caractères vient de `ent_sms::ovh::unites_gsm7` : le choix du codage ici et celui du fournisseur
//! (`codage_pour`) ne peuvent pas diverger (test dans `gabarits.rs`).

use ent_sms::ovh::unites_gsm7;

/// Codage d'un SMS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codage {
    /// Alphabet GSM 03.38 (7 bits) : 160 unités, 153 par segment au-delà.
    Gsm7,
    /// UCS-2 (16 bits) : 70 unités, 67 par segment au-delà.
    Ucs2,
}

/// Décompte d'un SMS prêt à partir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalyseSms {
    pub codage: Codage,
    /// Caractères (points de code) du texte.
    pub caracteres: usize,
    /// Unités du codage : septets (extension = 2) en GSM-7, unités UTF-16 en UCS-2.
    pub unites: usize,
    pub segments: usize,
}

/// Remplacement des signes typographiques par leur équivalent GSM-7 ; `None` : le caractère est conservé.
fn signe_gsm(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{2032}' | '\u{02BC}' => "'",
        '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{00AB}' | '\u{00BB}' | '\u{2033}' => "\"",
        '\u{2013}' | '\u{2014}' | '\u{2212}' | '\u{2010}' | '\u{2011}' | '\u{2012}'
        | '\u{2015}' => "-",
        '\u{2026}' => "...",
        '\u{00A0}' | '\u{202F}' | '\u{2009}' | '\u{2007}' | '\u{2008}' | '\u{200A}'
        | '\u{2002}' | '\u{2003}' | '\u{2004}' | '\u{2005}' | '\u{2006}' | '\u{3000}' => " ",
        '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{2060}' | '\u{FEFF}' | '\u{00AD}' => "",
        '\u{2022}' | '\u{00B7}' => "*",
        '\u{0153}' => "oe",
        '\u{0152}' => "OE",
        _ => return None,
    })
}

/// Lettres latines hors GSM-7 : version sans signe. Les lettres déjà dans GSM-7 (é, è, ù, à, ì, ò, ñ, ü, ö, ä…)
/// ne sont pas touchées.
fn lettre_simple(c: char) -> Option<char> {
    Some(match c {
        'ç' | 'ć' | 'č' => 'c',
        'Ć' | 'Č' => 'C',
        'â' | 'á' | 'ã' | 'ă' | 'ą' => 'a',
        'Â' | 'Á' | 'Ã' | 'Ă' | 'Ą' => 'A',
        'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
        'Ê' | 'Ë' | 'Ē' | 'Ę' | 'Ě' => 'E',
        'î' | 'ï' | 'í' | 'ı' | 'ī' => 'i',
        'Î' | 'Ï' | 'Í' | 'İ' | 'Ī' => 'I',
        'ô' | 'ó' | 'õ' | 'ő' | 'ō' => 'o',
        'Ô' | 'Ó' | 'Õ' | 'Ő' | 'Ō' => 'O',
        'û' | 'ú' | 'ű' | 'ū' | 'ů' => 'u',
        'Û' | 'Ú' | 'Ű' | 'Ū' | 'Ů' => 'U',
        'ÿ' | 'ý' => 'y',
        'Ý' | 'Ÿ' => 'Y',
        'ş' | 'ș' | 'š' | 'ś' => 's',
        'Ş' | 'Ș' | 'Š' | 'Ś' => 'S',
        'ğ' => 'g',
        'Ğ' => 'G',
        'ț' | 'ţ' | 'ť' => 't',
        'Ț' | 'Ţ' | 'Ť' => 'T',
        'ž' | 'ź' | 'ż' => 'z',
        'Ž' | 'Ź' | 'Ż' => 'Z',
        'ł' => 'l',
        'Ł' => 'L',
        'ń' | 'ň' => 'n',
        'Ń' | 'Ň' => 'N',
        'ř' => 'r',
        'Ř' => 'R',
        'đ' | 'ď' => 'd',
        'Đ' | 'Ď' => 'D',
        _ => return None,
    })
}

/// Signes typographiques seulement : à appliquer à la valeur d'une variable (prénom compris), qui ne doit jamais
/// être translittérée.
pub fn normaliser_signes(texte: &str) -> String {
    let mut s = String::with_capacity(texte.len());
    for c in texte.chars() {
        match signe_gsm(c) {
            Some(r) => s.push_str(r),
            None => s.push(c),
        }
    }
    s
}

/// Normalisation du **texte du gabarit** (R-N25) : signes typographiques, puis lettres latines hors GSM-7
/// translittérées. Un caractère hors alphabet qui n'a pas d'équivalent (arabe, cyrillique, chinois) est conservé :
/// le SMS passera en UCS-2, la langue reste lisible.
pub fn normaliser_gsm(texte: &str) -> String {
    let mut s = String::with_capacity(texte.len());
    for c in normaliser_signes(texte).chars() {
        if unites_gsm7(c).is_some() {
            s.push(c);
        } else if let Some(l) = lettre_simple(c) {
            s.push(l);
        } else {
            s.push(c);
        }
    }
    s
}

/// Codage, unités et segments d'un texte tel qu'il partira.
pub fn analyser(texte: &str) -> AnalyseSms {
    let caracteres = texte.chars().count();
    let gsm: Option<usize> = texte.chars().map(unites_gsm7).sum();
    let (codage, unites, seul, par_segment) = match gsm {
        Some(u) => (Codage::Gsm7, u, 160, 153),
        None => (Codage::Ucs2, texte.encode_utf16().count(), 70, 67),
    };
    let segments = if unites == 0 {
        0
    } else if unites <= seul {
        1
    } else {
        unites.div_ceil(par_segment)
    };
    AnalyseSms {
        codage,
        caracteres,
        unites,
        segments,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signes_typographiques_remplaces() {
        assert_eq!(
            normaliser_gsm("L’école – « ouverte »… ok"),
            "L'école - \" ouverte \"... ok"
        );
        assert_eq!(normaliser_gsm("12\u{a0}h\u{202f}30"), "12 h 30");
        assert_eq!(normaliser_gsm("a\u{200b}b"), "ab");
    }

    #[test]
    fn lettres_hors_gsm_translitterees_les_autres_conservees() {
        assert_eq!(
            normaliser_gsm("garçon, été, où, à, naïve, hôtel"),
            "garcon, été, où, à, naive, hotel"
        );
        assert_eq!(normaliser_gsm("cœur"), "coeur");
        // Dans GSM-7 : conservées (é è ù ì ò ñ ü ö ä).
        assert_eq!(normaliser_gsm("éèùìòñüöä"), "éèùìòñüöä");
        // Hors alphabet sans équivalent : conservé.
        assert_eq!(normaliser_gsm("Привіт"), "Привіт");
    }

    #[test]
    fn un_nom_propre_n_est_jamais_translittere() {
        assert_eq!(
            normaliser_signes("Françoise D’Ornano"),
            "Françoise D'Ornano"
        );
        assert_eq!(normaliser_signes("Çağla"), "Çağla");
    }

    #[test]
    fn segments_gsm7() {
        let a = analyser(&"a".repeat(160));
        assert_eq!((a.codage, a.unites, a.segments), (Codage::Gsm7, 160, 1));
        let a = analyser(&"a".repeat(161));
        assert_eq!((a.unites, a.segments), (161, 2));
        assert_eq!(analyser(&"a".repeat(306)).segments, 2);
        assert_eq!(analyser(&"a".repeat(307)).segments, 3);
        // L'extension coûte deux septets : 80 euros = 160 septets, 81 = 162.
        assert_eq!(analyser(&"€".repeat(80)).segments, 1);
        let a = analyser(&"€".repeat(81));
        assert_eq!((a.unites, a.segments), (162, 2));
        assert_eq!(analyser("").segments, 0);
    }

    #[test]
    fn segments_ucs2() {
        let a = analyser(&"я".repeat(70));
        assert_eq!((a.codage, a.unites, a.segments), (Codage::Ucs2, 70, 1));
        assert_eq!(analyser(&"я".repeat(71)).segments, 2);
        assert_eq!(analyser(&"я".repeat(134)).segments, 2);
        assert_eq!(analyser(&"я".repeat(135)).segments, 3);
        // Un caractère hors du plan de base compte deux unités.
        let a = analyser("😀");
        assert_eq!((a.caracteres, a.unites), (1, 2));
        // Un seul caractère hors GSM-7 fait basculer tout le message (CN-72).
        let a = analyser(&format!("{}ç", "a".repeat(100)));
        assert_eq!((a.codage, a.segments), (Codage::Ucs2, 2));
    }
}
