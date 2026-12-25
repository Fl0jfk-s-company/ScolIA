//! Modèle d'écran pur de l'espace famille d'une sortie.

pub(super) fn libelle_panier(choix: Option<&str>) -> &'static str {
    match choix {
        Some("etablissement") => "Choix actuel : panier préparé par l'établissement.",
        Some("famille") => "Choix actuel : repas préparé à la maison.",
        _ => "Aucun choix pour le moment.",
    }
}

/// Centimes en euros : « 12,50 € ».
pub(super) fn montant(centimes: i64) -> String {
    format!("{},{:02} €", centimes / 100, (centimes % 100).abs())
}

/// Compte des réponses au panier : (établissement, maison, sans réponse).
pub(super) fn compte_paniers<'a>(
    choix: impl Iterator<Item = Option<&'a str>>,
) -> (usize, usize, usize) {
    choix.fold((0, 0, 0), |(e, f, s), c| match c {
        Some("etablissement") => (e + 1, f, s),
        Some("famille") => (e, f + 1, s),
        _ => (e, f, s + 1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants_et_paniers() {
        assert_eq!(montant(1250), "12,50 €");
        assert_eq!(montant(5), "0,05 €");
        assert_eq!(libelle_panier(None), "Aucun choix pour le moment.");
        assert_eq!(
            compte_paniers(
                [
                    Some("famille"),
                    None,
                    Some("etablissement"),
                    Some("famille")
                ]
                .into_iter()
            ),
            (1, 2, 1)
        );
    }
}
