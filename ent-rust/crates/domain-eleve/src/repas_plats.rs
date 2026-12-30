//! Socle 40 (restauration), lot R5 — plats et allergènes (`docs/socles/40_RESTAURATION.md` §11.1).
//!
//! * un plat porte les **14 allergènes à déclaration obligatoire** (règlement UE 1169/2011, annexe II) ; chacun est
//!   `present`, `traces`, `absent` ou `non_renseigne` ; un plat neuf est entièrement « non renseigné » ;
//! * **R-RS20** : un plat dont un allergène est « non renseigné » **n'est pas publiable** ;
//! * aucune donnée sur une personne : un plat, des codes.
//!
//! Règles pures, sans base de données.

use serde::{Deserialize, Serialize};

/// Les 14 allergènes à déclaration obligatoire, dans l'ordre réglementaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Allergene {
    Gluten,
    Crustaces,
    Oeufs,
    Poisson,
    Arachides,
    Soja,
    Lait,
    FruitsACoque,
    Celeri,
    Moutarde,
    Sesame,
    Sulfites,
    Lupin,
    Mollusques,
}

impl Allergene {
    pub const TOUS: [Allergene; 14] = [
        Self::Gluten,
        Self::Crustaces,
        Self::Oeufs,
        Self::Poisson,
        Self::Arachides,
        Self::Soja,
        Self::Lait,
        Self::FruitsACoque,
        Self::Celeri,
        Self::Moutarde,
        Self::Sesame,
        Self::Sulfites,
        Self::Lupin,
        Self::Mollusques,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gluten => "gluten",
            Self::Crustaces => "crustaces",
            Self::Oeufs => "oeufs",
            Self::Poisson => "poisson",
            Self::Arachides => "arachides",
            Self::Soja => "soja",
            Self::Lait => "lait",
            Self::FruitsACoque => "fruits_a_coque",
            Self::Celeri => "celeri",
            Self::Moutarde => "moutarde",
            Self::Sesame => "sesame",
            Self::Sulfites => "sulfites",
            Self::Lupin => "lupin",
            Self::Mollusques => "mollusques",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUS.into_iter().find(|a| a.as_str() == s.trim())
    }

    /// Rang réglementaire (1 à 14), le même que `ent_repas_allergene.rang`.
    pub fn rang(self) -> usize {
        Self::TOUS
            .iter()
            .position(|a| *a == self)
            .map_or(0, |i| i + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresenceAllergene {
    Present,
    Traces,
    Absent,
    NonRenseigne,
}

impl PresenceAllergene {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Traces => "traces",
            Self::Absent => "absent",
            Self::NonRenseigne => "non_renseigne",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::Present,
            Self::Traces,
            Self::Absent,
            Self::NonRenseigne,
        ]
        .into_iter()
        .find(|p| p.as_str() == s.trim())
    }
}

/// Les 14 déclarations d'un plat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllergenesPlat {
    presences: [PresenceAllergene; 14],
}

impl Default for AllergenesPlat {
    /// Un plat neuf : tout est « non renseigné ».
    fn default() -> Self {
        Self {
            presences: [PresenceAllergene::NonRenseigne; 14],
        }
    }
}

impl AllergenesPlat {
    pub fn poser(&mut self, a: Allergene, p: PresenceAllergene) {
        self.presences[a.rang() - 1] = p;
    }

    pub fn presence(&self, a: Allergene) -> PresenceAllergene {
        self.presences[a.rang() - 1]
    }

    /// Les allergènes encore « non renseigné » (R-RS20), dans l'ordre réglementaire.
    pub fn manquants(&self) -> Vec<Allergene> {
        Allergene::TOUS
            .into_iter()
            .filter(|a| self.presence(*a) == PresenceAllergene::NonRenseigne)
            .collect()
    }

    pub fn complet(&self) -> bool {
        self.manquants().is_empty()
    }

    /// Le plat contient cet allergène, ou peut en contenir des traces : un élève à consigne d'éviction ne doit pas
    /// le recevoir sans l'option compatible (§12.1). « Non renseigné » compte aussi : dans le doute, on signale.
    pub fn a_signaler(&self, a: Allergene) -> bool {
        !matches!(self.presence(a), PresenceAllergene::Absent)
    }

    /// Allergènes présents ou en traces, pour l'affichage (« contient : lait, œufs »).
    pub fn contenus(&self) -> Vec<(Allergene, PresenceAllergene)> {
        Allergene::TOUS
            .into_iter()
            .map(|a| (a, self.presence(a)))
            .filter(|(_, p)| matches!(p, PresenceAllergene::Present | PresenceAllergene::Traces))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CategoriePlat {
    Entree,
    Plat,
    Accompagnement,
    Laitage,
    Dessert,
    Autre,
}

impl CategoriePlat {
    pub const TOUTES: [CategoriePlat; 6] = [
        Self::Entree,
        Self::Plat,
        Self::Accompagnement,
        Self::Laitage,
        Self::Dessert,
        Self::Autre,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Entree => "entree",
            Self::Plat => "plat",
            Self::Accompagnement => "accompagnement",
            Self::Laitage => "laitage",
            Self::Dessert => "dessert",
            Self::Autre => "autre",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|c| c.as_str() == s.trim())
    }
}

/// Labels de qualité (EGalim).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelPlat {
    Bio,
    LabelRouge,
    Aop,
    Igp,
    PecheDurable,
    FaitMaison,
}

impl LabelPlat {
    pub const TOUS: [LabelPlat; 6] = [
        Self::Bio,
        Self::LabelRouge,
        Self::Aop,
        Self::Igp,
        Self::PecheDurable,
        Self::FaitMaison,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bio => "bio",
            Self::LabelRouge => "label_rouge",
            Self::Aop => "aop",
            Self::Igp => "igp",
            Self::PecheDurable => "peche_durable",
            Self::FaitMaison => "fait_maison",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUS.into_iter().find(|l| l.as_str() == s.trim())
    }
}

/// Refus de règle sur un plat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusPlat {
    LibelleInvalide,
    OrigineInvalide,
    CategorieInconnue,
    AllergeneInconnu,
    PresenceInconnue,
    LabelInconnu,
}

impl RefusPlat {
    pub fn message(self) -> &'static str {
        match self {
            Self::LibelleInvalide => "libellé du plat : 1 à 160 caractères",
            Self::OrigineInvalide => "origine de la viande : 1 à 80 caractères, ou aucune",
            Self::CategorieInconnue => "catégorie de plat inconnue",
            Self::AllergeneInconnu => {
                "allergène inconnu (les 14 allergènes réglementaires seulement)"
            }
            Self::PresenceInconnue => {
                "présence d'allergène inconnue (présent, traces, absent, non renseigné)"
            }
            Self::LabelInconnu => "label inconnu",
        }
    }
}

/// Libellé propre : sans blancs de bord ni retours à la ligne, 1 à 160 caractères.
pub fn valider_libelle_plat(s: &str) -> Result<String, RefusPlat> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > 160 || t.chars().any(char::is_control) {
        return Err(RefusPlat::LibelleInvalide);
    }
    Ok(t.to_string())
}

/// Origine de la viande : absente (`None` ou blanc) ou 1 à 80 caractères.
pub fn valider_origine_viande(s: Option<&str>) -> Result<Option<String>, RefusPlat> {
    match s.map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) if t.chars().count() > 80 || t.chars().any(char::is_control) => {
            Err(RefusPlat::OrigineInvalide)
        }
        Some(t) => Ok(Some(t.to_string())),
    }
}

/// R-RS20 : parmi des plats (libellé, déclarations), ceux qui ne sont pas publiables, avec leurs allergènes
/// « non renseigné ». Vide : tout peut être publié.
pub fn plats_non_publiables(plats: &[(String, AllergenesPlat)]) -> Vec<(&str, Vec<Allergene>)> {
    plats
        .iter()
        .filter(|(_, a)| !a.complet())
        .map(|(l, a)| (l.as_str(), a.manquants()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quatorze_allergenes_dans_l_ordre_reglementaire() {
        assert_eq!(Allergene::TOUS.len(), 14);
        for (i, a) in Allergene::TOUS.iter().enumerate() {
            assert_eq!(a.rang(), i + 1);
            assert_eq!(Allergene::parse(a.as_str()), Some(*a));
        }
        assert_eq!(Allergene::parse("allergie"), None);
    }

    #[test]
    fn un_plat_neuf_n_est_pas_publiable_r_rs20() {
        let a = AllergenesPlat::default();
        assert!(!a.complet());
        assert_eq!(a.manquants().len(), 14);
        let plats = vec![("Gratin".to_string(), a)];
        assert_eq!(plats_non_publiables(&plats).len(), 1);
    }

    #[test]
    fn un_plat_est_publiable_quand_les_quatorze_sont_renseignes() {
        let mut a = AllergenesPlat::default();
        for al in Allergene::TOUS {
            a.poser(al, PresenceAllergene::Absent);
        }
        a.poser(Allergene::Lait, PresenceAllergene::Present);
        a.poser(Allergene::Gluten, PresenceAllergene::Traces);
        assert!(a.complet());
        assert!(plats_non_publiables(&[("Gratin".to_string(), a.clone())]).is_empty());
        assert_eq!(
            a.contenus(),
            vec![
                (Allergene::Gluten, PresenceAllergene::Traces),
                (Allergene::Lait, PresenceAllergene::Present)
            ]
        );
        assert!(
            a.a_signaler(Allergene::Lait)
                && a.a_signaler(Allergene::Gluten)
                && !a.a_signaler(Allergene::Soja)
        );
    }

    #[test]
    fn un_seul_non_renseigne_suffit_a_bloquer_et_est_nomme() {
        let mut a = AllergenesPlat::default();
        for al in Allergene::TOUS {
            a.poser(al, PresenceAllergene::Absent);
        }
        a.poser(Allergene::Sesame, PresenceAllergene::NonRenseigne);
        let plats = vec![("Houmous".to_string(), a)];
        assert_eq!(
            plats_non_publiables(&plats),
            vec![("Houmous", vec![Allergene::Sesame])]
        );
    }

    #[test]
    fn dans_le_doute_on_signale() {
        let a = AllergenesPlat::default();
        assert!(
            a.a_signaler(Allergene::Arachides),
            "non renseigné : signalé à la cuisine"
        );
    }

    #[test]
    fn libelles_et_origines() {
        assert_eq!(
            valider_libelle_plat("  Hachis parmentier ").unwrap(),
            "Hachis parmentier"
        );
        assert_eq!(valider_libelle_plat("   "), Err(RefusPlat::LibelleInvalide));
        assert_eq!(
            valider_libelle_plat("a\nb"),
            Err(RefusPlat::LibelleInvalide)
        );
        assert_eq!(
            valider_libelle_plat(&"x".repeat(161)),
            Err(RefusPlat::LibelleInvalide)
        );
        assert_eq!(valider_origine_viande(Some("  ")).unwrap(), None);
        assert_eq!(
            valider_origine_viande(Some("France")).unwrap().as_deref(),
            Some("France")
        );
        assert_eq!(
            valider_origine_viande(Some(&"y".repeat(81))),
            Err(RefusPlat::OrigineInvalide)
        );
    }

    #[test]
    fn categories_labels_et_presences() {
        for c in CategoriePlat::TOUTES {
            assert_eq!(CategoriePlat::parse(c.as_str()), Some(c));
        }
        for l in LabelPlat::TOUS {
            assert_eq!(LabelPlat::parse(l.as_str()), Some(l));
        }
        for p in [
            PresenceAllergene::Present,
            PresenceAllergene::Traces,
            PresenceAllergene::Absent,
            PresenceAllergene::NonRenseigne,
        ] {
            assert_eq!(PresenceAllergene::parse(p.as_str()), Some(p));
        }
        assert_eq!(CategoriePlat::parse("boisson"), None);
    }
}
