//! Socle 40 (restauration), lot R5 — menus versionnés (`docs/socles/40_RESTAURATION.md` §11.1).
//!
//! Un menu est la liste ordonnée de plats d'un service un jour donné, avec des **options** (plat A, plat B,
//! végétarien). Il a des **versions** : brouillon → publié → remplacé. Une version publiée ne se modifie plus ; la
//! modifier crée une nouvelle version avec un **motif codé** (rupture, livraison, erreur, autre).
//!
//! Règles pures : codes, contrôle des allergènes à la publication (R-RS20), avertissement végétarien (R-RS21).

use serde::{Deserialize, Serialize};

use crate::repas_plats::Allergene;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionMenu {
    A,
    B,
    Vegetarien,
    Defaut,
}

impl OptionMenu {
    pub const TOUTES: [OptionMenu; 4] = [Self::A, Self::B, Self::Vegetarien, Self::Defaut];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::B => "b",
            Self::Vegetarien => "vegetarien",
            Self::Defaut => "defaut",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|o| o.as_str() == s.trim())
    }
}

/// Motif (codé, jamais libre) de la modification d'un menu déjà publié.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotifModificationMenu {
    Rupture,
    Livraison,
    Erreur,
    Autre,
}

impl MotifModificationMenu {
    pub const TOUS: [MotifModificationMenu; 4] =
        [Self::Rupture, Self::Livraison, Self::Erreur, Self::Autre];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rupture => "rupture",
            Self::Livraison => "livraison",
            Self::Erreur => "erreur",
            Self::Autre => "autre",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUS.into_iter().find(|m| m.as_str() == s.trim())
    }

    /// Phrase fixe montrée aux familles : « modifié : produit en rupture ».
    pub fn libelle(self) -> &'static str {
        match self {
            Self::Rupture => "produit en rupture",
            Self::Livraison => "problème de livraison",
            Self::Erreur => "correction d'une erreur",
            Self::Autre => "autre raison",
        }
    }
}

/// Un plat d'un menu à publier, tel que le contrôle le lit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatDuMenu {
    pub libelle: String,
    pub vegetarien: bool,
    pub option: Option<OptionMenu>,
    /// Allergènes encore « non renseigné ».
    pub manquants: Vec<Allergene>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlePublication {
    /// Plats bloquants : `(libellé, allergènes non renseignés)` (R-RS20).
    pub bloquants: Vec<(String, Vec<Allergene>)>,
    /// Le menu n'a aucune ligne.
    pub vide: bool,
}

impl ControlePublication {
    pub fn publiable(&self) -> bool {
        !self.vide && self.bloquants.is_empty()
    }
}

/// R-RS20 : un menu vide ou contenant un plat aux allergènes « non renseigné » n'est pas publiable.
pub fn controler_publication(plats: &[PlatDuMenu]) -> ControlePublication {
    ControlePublication {
        vide: plats.is_empty(),
        bloquants: plats
            .iter()
            .filter(|p| !p.manquants.is_empty())
            .map(|p| (p.libelle.clone(), p.manquants.clone()))
            .collect(),
    }
}

/// R-RS21 : un plat ou une option végétarienne dans le menu du jour. Avertissement (pas un blocage) à la
/// publication : au moins un menu végétarien dans la semaine (L. 230-5-6).
pub fn a_un_choix_vegetarien(plats: &[PlatDuMenu]) -> bool {
    plats
        .iter()
        .any(|p| p.vegetarien || p.option == Some(OptionMenu::Vegetarien))
}

/// La semaine (les menus publiés ou à publier de lundi à dimanche) offre-t-elle au moins un choix végétarien ?
pub fn semaine_a_un_choix_vegetarien(jours_avec_choix_vegetarien: &[bool]) -> bool {
    jours_avec_choix_vegetarien.iter().any(|b| *b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plat(l: &str, veg: bool, manquants: Vec<Allergene>) -> PlatDuMenu {
        PlatDuMenu {
            libelle: l.into(),
            vegetarien: veg,
            option: None,
            manquants,
        }
    }

    #[test]
    fn un_menu_vide_n_est_pas_publiable() {
        let c = controler_publication(&[]);
        assert!(c.vide && !c.publiable());
    }

    #[test]
    fn un_plat_non_renseigne_bloque_et_est_nomme() {
        let c = controler_publication(&[
            plat("Riz", true, vec![]),
            plat("Houmous", true, vec![Allergene::Sesame]),
        ]);
        assert!(!c.publiable());
        assert_eq!(
            c.bloquants,
            vec![("Houmous".to_string(), vec![Allergene::Sesame])]
        );
    }

    #[test]
    fn un_menu_complet_est_publiable() {
        assert!(controler_publication(&[plat("Riz", true, vec![])]).publiable());
    }

    #[test]
    fn choix_vegetarien_par_plat_ou_par_option() {
        assert!(!a_un_choix_vegetarien(&[plat("Poulet", false, vec![])]));
        assert!(a_un_choix_vegetarien(&[plat("Gratin", true, vec![])]));
        let mut p = plat("Lasagnes", false, vec![]);
        p.option = Some(OptionMenu::Vegetarien);
        assert!(a_un_choix_vegetarien(&[p]));
        assert!(!semaine_a_un_choix_vegetarien(&[false, false]));
        assert!(semaine_a_un_choix_vegetarien(&[false, true]));
    }

    #[test]
    fn codes_stables_et_motifs_fixes() {
        for o in OptionMenu::TOUTES {
            assert_eq!(OptionMenu::parse(o.as_str()), Some(o));
        }
        for m in MotifModificationMenu::TOUS {
            assert_eq!(MotifModificationMenu::parse(m.as_str()), Some(m));
            assert!(!m.libelle().is_empty());
        }
        assert_eq!(MotifModificationMenu::parse("parce que"), None);
    }
}
