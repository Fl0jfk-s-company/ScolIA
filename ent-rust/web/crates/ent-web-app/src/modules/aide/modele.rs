//! Calculs du centre d'aide, sans vue.

use ent_types::aide::FicheVue;

/// Avancement du parcours : lues, total, et la première fiche qui reste.
pub fn avancement(parcours: &[FicheVue]) -> (usize, usize, Option<&FicheVue>) {
    (
        parcours.iter().filter(|f| f.lue).count(),
        parcours.len(),
        parcours.iter().find(|f| !f.lue),
    )
}

pub fn phrase_avancement(parcours: &[FicheVue]) -> String {
    match avancement(parcours) {
        (_, _, None) => "Vous avez tout vu. Ces fiches restent là si besoin.".into(),
        (0, n, _) => format!("{n} fiches courtes, dix minutes en tout."),
        (l, n, Some(f)) => format!("{l} sur {n} déjà lues. La suivante : {}.", f.titre),
    }
}

/// L'écran lui-même n'est pas proposé comme destination : on y est.
pub fn lien_utile(lien: Option<&str>, chemin: &str) -> Option<String> {
    lien.filter(|l| *l != chemin).map(Into::into)
}

/// Où reprendre la visite guidée : la première fiche non lue, ou le début quand tout est lu.
pub fn premiere_a_voir(parcours: &[ent_types::aide::FicheVue]) -> usize {
    parcours.iter().position(|f| !f.lue).unwrap_or(0)
}

#[cfg(test)]
mod tests_visite {
    use super::*;
    use ent_types::aide::FicheVue;

    #[test]
    fn la_visite_reprend_ou_elle_s_est_arretee() {
        let f = |lue| FicheVue {
            code: "c".into(),
            titre: "t".into(),
            etapes: vec![],
            astuce: None,
            lien: None,
            lue,
        };
        assert_eq!(premiere_a_voir(&[f(true), f(false), f(false)]), 1);
        assert_eq!(premiere_a_voir(&[f(true), f(true)]), 0);
        assert_eq!(premiere_a_voir(&[]), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(titre: &str, lue: bool) -> FicheVue {
        FicheVue {
            code: titre.into(),
            titre: titre.into(),
            etapes: Vec::new(),
            astuce: None,
            lien: None,
            lue,
        }
    }

    #[test]
    fn le_parcours_dit_ou_on_en_est() {
        assert!(phrase_avancement(&[f("a", false), f("b", false)]).starts_with("2 fiches"));
        assert_eq!(
            phrase_avancement(&[f("a", true), f("b", false)]),
            "1 sur 2 déjà lues. La suivante : b."
        );
        assert!(phrase_avancement(&[f("a", true)]).starts_with("Vous avez tout vu"));
    }

    #[test]
    fn on_ne_renvoie_pas_a_la_page_ouverte() {
        assert_eq!(lien_utile(Some("/web/appel"), "/web/appel"), None);
        assert_eq!(
            lien_utile(Some("/web/appel"), "/web").as_deref(),
            Some("/web/appel")
        );
        assert_eq!(lien_utile(None, "/web"), None);
    }
}
