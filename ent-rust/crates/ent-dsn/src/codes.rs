//! Codes de cotisation individuelle (`S21.G00.81.001`) proposés par défaut, et rattachement à une base assujettie.
//!
//! Source : fiche consigne MSA AID-001 « Déclaration des cotisations » (nomenclature NEODeS commune aux régimes), lue le
//! 26-12-2026 : <https://www.msa.fr/lfp/documents/11566/81117176/1-fiche-consigne-msa-declaration-des-cotisations.pdf>.
//! Les libellés des codes y figurent ; le choix du code pour chaque rubrique du bulletin et le rattachement aux bases restent
//! **à contrôler avec DSN-Val**. Une rubrique absente de cette table n'a pas de code proposé : il se saisit à l'écran.

/// Destinataire d'une cotisation : un identifiant d'organisme à saisir par famille.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Famille {
    Urssaf,
    Retraite,
    Prevoyance,
    Mutuelle,
}

impl Famille {
    pub fn code(self) -> &'static str {
        match self {
            Famille::Urssaf => "urssaf",
            Famille::Retraite => "retraite",
            Famille::Prevoyance => "prevoyance",
            Famille::Mutuelle => "mutuelle",
        }
    }

    pub fn lire(c: &str) -> Option<Famille> {
        [
            Famille::Urssaf,
            Famille::Retraite,
            Famille::Prevoyance,
            Famille::Mutuelle,
        ]
        .into_iter()
        .find(|f| f.code() == c)
    }

    pub fn libelle(self) -> &'static str {
        match self {
            Famille::Urssaf => "URSSAF",
            Famille::Retraite => "la retraite complémentaire (Agirc-Arrco)",
            Famille::Prevoyance => "la prévoyance",
            Famille::Mutuelle => "la complémentaire santé",
        }
    }
}

/// `(rubrique du bulletin, code de cotisation, famille)`. Les deux parts (salariale et patronale) portent le même code.
pub const CODES_PROPOSES: &[(&str, &str, Famille)] = &[
    ("maladie_maternite_invalidite_deces", "075", Famille::Urssaf),
    ("vieillesse_plafonnee", "076", Famille::Urssaf),
    ("vieillesse_deplafonnee", "076", Famille::Urssaf),
    ("allocations_familiales", "074", Famille::Urssaf),
    ("accident_travail_maladie_pro", "045", Famille::Urssaf),
    ("fnal", "049", Famille::Urssaf),
    ("contribution_solidarite_autonomie", "068", Famille::Urssaf),
    ("assurance_chomage", "040", Famille::Urssaf),
    ("ags", "048", Famille::Urssaf),
    ("contribution_dialogue_social", "100", Famille::Urssaf),
    ("formation_professionnelle", "128", Famille::Urssaf),
    ("cpf_cdd", "129", Famille::Urssaf),
    ("reduction_generale", "018", Famille::Urssaf),
    ("csg_deductible", "072", Famille::Urssaf),
    ("csg_non_deductible", "072", Famille::Urssaf),
    ("crds", "079", Famille::Urssaf),
    ("retraite_complementaire_t1", "131", Famille::Retraite),
    ("retraite_complementaire_t2", "131", Famille::Retraite),
    ("ceg_t1", "131", Famille::Retraite),
    ("ceg_t2", "131", Famille::Retraite),
    ("cet", "131", Famille::Retraite),
    ("apec", "132", Famille::Retraite),
    ("reduction_generale_retraite", "106", Famille::Retraite),
    ("prevoyance", "059", Famille::Prevoyance),
    ("mutuelle", "059", Famille::Mutuelle),
];

/// Codes de base (`S21.G00.78.001`) auxquels un code de cotisation se rattache, par ordre de préférence.
pub fn bases_de(code: &str) -> &'static [&'static str] {
    match code {
        "040" | "048" => &["07"],
        "059" => &["31"],
        "072" | "079" => &["04"],
        "076" => &["02", "03"],
        _ => &["03"],
    }
}
