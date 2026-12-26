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
