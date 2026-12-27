//! Vocabulaire fermé de la visio (§7, §24). Les codes sont ceux des `CHECK` de la migration 2660.

use serde::{Deserialize, Serialize};

macro_rules! vocab {
    ($(#[$m:meta])* $nom:ident { $($var:ident => $code:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $nom { $(#[serde(rename = $code)] $var),+ }
        impl $nom {
            pub const TOUS: &'static [$nom] = &[$($nom::$var),+];
            pub fn code(self) -> &'static str { match self { $($nom::$var => $code),+ } }
            pub fn depuis_code(c: &str) -> Option<$nom> { match c { $($code => Some($nom::$var),)+ _ => None } }
        }
    };
}

vocab! {
    /// Contexte d'où naît une salle (R-VI1 : jamais de salle sans contexte).
    Contexte {
        Seance => "seance", Rdv => "rdv", Reunion => "reunion", Conseil => "conseil",
        Instance => "instance", Fil => "fil", Permanence => "permanence", Continuite => "continuite",
        Essai => "essai",
    }
}

vocab! {
    /// Rôle dans une salle (§9).
    RoleSalle {
        Hote => "hote", Cohote => "cohote", Intervenant => "intervenant",
        Participant => "participant", Observateur => "observateur",
    }
}

vocab! {
    /// État d'une salle.
    EtatSalle { Prete => "prete", Ouverte => "ouverte", Fermee => "fermee" }
}

vocab! {
    /// Qualité d'une personne vis-à-vis de l'établissement (sert aux règles sur les mineurs et les extérieurs).
    Qualite {
        Personnel => "personnel", Eleve => "eleve", EleveMajeur => "eleve_majeur",
        Parent => "parent", ParentSansCompte => "parent_sans_compte", Exterieur => "exterieur",
    }
}

vocab! {
    /// Cause de fermeture ou d'exclusion (codée, jamais de texte libre).
    CauseFermeture {
        Hote => "hote", Horaire => "horaire", DernierAdulte => "dernier_adulte",
        AucunEleve => "aucun_eleve", ContexteAnnule => "contexte_annule",
    }
}

vocab! {
    /// Statut résumé d'un élève pour la proposition d'appel (R-VI20, R-VI21).
    StatutPresence {
        Present => "present", Retard => "retard", SortiTot => "sorti_tot", JamaisConnecte => "jamais_connecte",
    }
}

impl Qualite {
    /// Mineur présumé (les élèves majeurs sont des adultes pour le droit à l'image, §6.4).
    pub fn est_eleve_mineur(self) -> bool {
        self == Qualite::Eleve
    }
    /// « Adulte de l'établissement » au sens de R-VI11, R-VI12 et R-VI18.
    pub fn est_adulte_etablissement(self) -> bool {
        self == Qualite::Personnel
    }
    /// Extérieur au sens de R-VI8 et R-VI18 : salle d'attente obligatoire.
    pub fn est_exterieur(self) -> bool {
        matches!(self, Qualite::Exterieur | Qualite::ParentSansCompte)
    }
}
