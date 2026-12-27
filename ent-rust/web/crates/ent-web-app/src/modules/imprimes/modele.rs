//! Règles d'affichage des masques de boîtes à téléphones, sans DOM.

use ent_types::masques::MasqueClasseDto;

/// Deux feuilles par bac ; un second bac ne sert qu'aux classes qui débordent.
pub fn nombre_pages(classes: &[MasqueClasseDto], choisies: &[String], second_bac: bool) -> usize {
    classes
        .iter()
        .filter(|c| c.effectif > 0 && (choisies.is_empty() || choisies.contains(&c.classe)))
        .map(|c| {
            if second_bac && !c.sans_encoche.is_empty() {
                4
            } else {
                2
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classe(nom: &str, effectif: u32, trop: usize) -> MasqueClasseDto {
        MasqueClasseDto {
            classe: nom.into(),
            effectif,
            vides: 0,
            sans_encoche: vec!["X".into(); trop],
            retouches: vec![],
            non_nommes: 0,
        }
    }

    #[test]
    fn deux_pages_par_bac() {
        let l = [
            classe("3A", 30, 0),
            classe("3B", 50, 2),
            classe("VIDE", 0, 0),
        ];
        assert_eq!(nombre_pages(&l, &[], false), 4);
        assert_eq!(nombre_pages(&l, &[], true), 6);
        assert_eq!(nombre_pages(&l, &["3A".into()], true), 2);
    }
}
