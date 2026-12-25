//! Code-barres Code 128 (jeu B : lettres, chiffres et ponctuation ASCII), pour le numéro de badge d'une carte.

/// Largeurs des barres et des espaces (en modules) des 106 symboles, puis du motif d'arrêt.
const MOTIFS: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212",
    "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221",
    "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221",
    "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321",
    "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131",
    "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111",
    "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114",
    "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242",
    "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];
const DEPART_B: u32 = 104;
const ARRET: usize = 106;

/// Largeurs alternées barre, espace, barre… Rien si le texte sort du jeu B.
pub(crate) fn largeurs(texte: &str) -> Option<Vec<u8>> {
    if texte.is_empty() || !texte.bytes().all(|c| (32..127).contains(&c)) {
        return None;
    }
    let mut valeurs = vec![DEPART_B];
    valeurs.extend(texte.bytes().map(|c| u32::from(c - 32)));
    let cle = valeurs
        .iter()
        .enumerate()
        .map(|(i, v)| v * (i.max(1) as u32))
        .sum::<u32>()
        % 103;
    valeurs.push(cle);
    Some(
        valeurs
            .into_iter()
            .map(|v| v as usize)
            .chain([ARRET])
            .flat_map(|v| MOTIFS[v].bytes().map(|c| c - b'0'))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn la_table_est_coherente() {
        for (i, m) in MOTIFS.iter().enumerate() {
            let total: u32 = m.bytes().map(|c| u32::from(c - b'0')).sum();
            assert_eq!(total, if i == ARRET { 13 } else { 11 }, "symbole {i}");
        }
        assert_eq!(MOTIFS.iter().collect::<HashSet<_>>().len(), MOTIFS.len());
    }

    #[test]
    fn un_texte_hors_jeu_est_refuse() {
        assert!(largeurs("").is_none());
        assert!(largeurs("é1").is_none());
        // Départ, deux caractères, clé, arrêt : 4 × 6 largeurs + 7.
        assert_eq!(largeurs("A1").map(|l| l.len()), Some(31));
    }
}
