//! Catalogue **fermé** de rubriques (D-048) : livré par ScolIA, jamais créé par l'établissement. Chaque rubrique a un code stable, un
//! libellé du bulletin clarifié, une nature et un rang d'ordre de calcul. Le moteur n'émet que des lignes de ce catalogue.

use crate::types::Nature;

pub struct Rubrique {
    pub code: &'static str,
    pub libelle: &'static str,
    pub nature: Nature,
    pub ordre: u32,
}

macro_rules! rub {
    ($c:expr, $l:expr, $n:expr, $o:expr) => {
        Rubrique {
            code: $c,
            libelle: $l,
            nature: $n,
            ordre: $o,
        }
    };
}

use Nature::*;

pub const SALAIRE_BASE: &str = "salaire_base";
pub const ABSENCE_NON_REMUNEREE: &str = "absence_non_remuneree";
pub const ABSENCE_ARRET: &str = "absence_arret";
pub const ABSENCE_CONGE: &str = "absence_conge";
pub const MAINTIEN: &str = "maintien_salaire";
pub const PRIME_ANCIENNETE: &str = "prime_anciennete";
pub const PRIME_PREFIXE: &str = "prime_";
pub const HEURES_SUP: &str = "heures_supplementaires";
pub const HEURES_COMPL: &str = "heures_complementaires";
pub const AVANTAGES_NATURE: &str = "avantages_nature";
pub const MALADIE: &str = "maladie_maternite_invalidite_deces";
pub const VIEILLESSE_PLAFONNEE: &str = "vieillesse_plafonnee";
pub const VIEILLESSE_DEPLAFONNEE: &str = "vieillesse_deplafonnee";
pub const ALLOCATIONS_FAMILIALES: &str = "allocations_familiales";
pub const AT_MP: &str = "accident_travail_maladie_pro";
pub const FNAL: &str = "fnal";
pub const CSA: &str = "contribution_solidarite_autonomie";
pub const VERSEMENT_MOBILITE: &str = "versement_mobilite";
pub const CHOMAGE: &str = "assurance_chomage";
pub const AGS: &str = "ags";
pub const RETRAITE_T1: &str = "retraite_complementaire_t1";
pub const RETRAITE_T2: &str = "retraite_complementaire_t2";
pub const CEG_T1: &str = "ceg_t1";
pub const CEG_T2: &str = "ceg_t2";
pub const CET: &str = "cet";
pub const APEC: &str = "apec";
pub const PREVOYANCE: &str = "prevoyance";
pub const MUTUELLE: &str = "mutuelle";
pub const FORMATION: &str = "formation_professionnelle";
pub const DIALOGUE_SOCIAL: &str = "contribution_dialogue_social";
pub const CPF_CDD: &str = "cpf_cdd";
/// Contribution patronale sur la part exonérée d'une rupture conventionnelle ou d'une mise à la retraite (CSS, art. L137-12).
pub const CONTRIBUTION_RUPTURE: &str = "contribution_rupture";
/// Codes des primes du solde de tout compte que le moteur traite à part (RH19).
pub const PRIME_RUPTURE_CSG_SEULE: &str = "indemnite_rupture_csg";
pub const PRIME_ASSIETTE_CONTRIBUTION_RUPTURE: &str = "assiette_contribution_rupture";
pub const REDUCTION_HS_SAL: &str = "reduction_cotisations_hs";
pub const RGDU: &str = "reduction_generale";
/// Part de la réduction générale imputée sur la retraite complémentaire (organisme Agirc-Arrco).
pub const RGDU_RETRAITE: &str = "reduction_generale_retraite";
pub const CSG_DEDUCTIBLE: &str = "csg_deductible";
pub const CSG_NON_DEDUCTIBLE: &str = "csg_non_deductible";
pub const CRDS: &str = "crds";
pub const NON_SOUMIS_PRIMES: &str = "primes_non_soumises";
pub const NON_SOUMIS_FRAIS: &str = "remboursement_frais";
pub const PAS: &str = "prelevement_source";
pub const REPRISE_AVANTAGES: &str = "reprise_avantages_nature";
pub const ACOMPTE: &str = "acompte";
pub const SAISIE: &str = "saisie_sur_salaire";

pub const CATALOGUE: &[Rubrique] = &[
    rub!(SALAIRE_BASE, "Salaire de base", Gain, 100),
    rub!(ABSENCE_NON_REMUNEREE, "Absence non rémunérée", Gain, 110),
    rub!(ABSENCE_ARRET, "Absence pour arrêt", Gain, 111),
    rub!(ABSENCE_CONGE, "Absence pour congé", Gain, 112),
    rub!(MAINTIEN, "Maintien de salaire", Gain, 120),
    rub!(PRIME_ANCIENNETE, "Prime d'ancienneté", Gain, 130),
    rub!(PRIME_PREFIXE, "Prime", Gain, 140),
    rub!(HEURES_SUP, "Heures supplémentaires", Gain, 150),
    rub!(HEURES_COMPL, "Heures complémentaires", Gain, 160),
    rub!(AVANTAGES_NATURE, "Avantages en nature", Gain, 170),
    rub!(
        MALADIE,
        "Sécurité sociale : maladie, maternité, invalidité, décès",
        Cotisation,
        200
    ),
    rub!(
        VIEILLESSE_PLAFONNEE,
        "Sécurité sociale : vieillesse plafonnée",
        Cotisation,
        210
    ),
    rub!(
        VIEILLESSE_DEPLAFONNEE,
        "Sécurité sociale : vieillesse déplafonnée",
        Cotisation,
        211
    ),
    rub!(
        ALLOCATIONS_FAMILIALES,
        "Allocations familiales",
        Cotisation,
        220
    ),
    rub!(
        AT_MP,
        "Accidents du travail, maladies professionnelles",
        Cotisation,
        230
    ),
    rub!(FNAL, "FNAL", Cotisation, 240),
    rub!(CSA, "Contribution solidarité autonomie", Cotisation, 241),
    rub!(VERSEMENT_MOBILITE, "Versement mobilité", Cotisation, 242),
    rub!(CHOMAGE, "Assurance chômage", Cotisation, 250),
    rub!(AGS, "AGS", Cotisation, 251),
    rub!(
        RETRAITE_T1,
        "Retraite complémentaire tranche 1",
        Cotisation,
        260
    ),
    rub!(
        RETRAITE_T2,
        "Retraite complémentaire tranche 2",
        Cotisation,
        261
    ),
    rub!(
        CEG_T1,
        "Contribution d'équilibre général tranche 1",
        Cotisation,
        262
    ),
    rub!(
        CEG_T2,
        "Contribution d'équilibre général tranche 2",
        Cotisation,
        263
    ),
    rub!(CET, "Contribution d'équilibre technique", Cotisation, 264),
    rub!(APEC, "APEC", Cotisation, 270),
    rub!(PREVOYANCE, "Prévoyance", Cotisation, 280),
    rub!(MUTUELLE, "Complémentaire santé", Cotisation, 281),
    rub!(
        FORMATION,
        "Contribution à la formation professionnelle",
        Cotisation,
        290
    ),
    rub!(
        DIALOGUE_SOCIAL,
        "Contribution au dialogue social",
        Cotisation,
        291
    ),
    rub!(CPF_CDD, "Contribution CPF pour les CDD", Cotisation, 292),
    rub!(
        CONTRIBUTION_RUPTURE,
        "Contribution patronale sur l'indemnité de rupture",
        Cotisation,
        293
    ),
    rub!(
        REDUCTION_HS_SAL,
        "Réduction de cotisations sur heures supplémentaires",
        Reduction,
        300
    ),
    rub!(RGDU, "Réduction générale dégressive unique", Reduction, 310),
    rub!(
        RGDU_RETRAITE,
        "Réduction générale, part retraite complémentaire",
        Reduction,
        311
    ),
    rub!(CSG_DEDUCTIBLE, "CSG déductible", Cotisation, 400),
    rub!(CSG_NON_DEDUCTIBLE, "CSG non déductible", Cotisation, 401),
    rub!(CRDS, "CRDS", Cotisation, 402),
    rub!(NON_SOUMIS_PRIMES, "Primes non soumises", NonSoumis, 500),
    rub!(NON_SOUMIS_FRAIS, "Remboursement de frais", NonSoumis, 510),
    rub!(
        REPRISE_AVANTAGES,
        "Reprise des avantages en nature",
        Retenue,
        600
    ),
    rub!(PAS, "Prélèvement à la source", Retenue, 610),
    rub!(ACOMPTE, "Acompte", Retenue, 620),
    rub!(SAISIE, "Saisie sur salaire", Retenue, 630),
];

/// Rang d'ordre d'une rubrique du catalogue ; `None` hors catalogue. Les primes (`prime_<code>`) relèvent de `prime_`.
pub fn ordre(code: &str) -> Option<u32> {
    CATALOGUE
        .iter()
        .find(|r| r.code == code)
        .or_else(|| {
            if code.starts_with(PRIME_PREFIXE) {
                CATALOGUE.iter().find(|r| r.code == PRIME_PREFIXE)
            } else {
                None
            }
        })
        .map(|r| r.ordre)
}

/// Les lignes du solde de tout compte passent par les primes : elles gardent leur vrai nom sur le bulletin et le reçu.
const LIBELLES_SORTIE: &[(&str, &str)] = &[
    ("indemnite_precarite", "Indemnité de fin de contrat (CDD)"),
    (
        "indemnite_conges_payes",
        "Indemnité compensatrice de congés payés",
    ),
    ("indemnite_rupture", "Indemnité de rupture du contrat"),
    (
        "indemnite_rupture_imposable",
        "Indemnité de rupture, part soumise",
    ),
    ("indemnite_preavis", "Indemnité compensatrice de préavis"),
];

pub fn libelle(code: &str) -> Option<&'static str> {
    if let Some(reste) = code.strip_prefix(PRIME_PREFIXE) {
        if let Some((_, l)) = LIBELLES_SORTIE.iter().find(|(c, _)| *c == reste) {
            return Some(l);
        }
    }
    CATALOGUE.iter().find(|r| r.code == code).map(|r| r.libelle)
}

#[cfg(test)]
mod essais_libelles_de_sortie {
    use super::*;

    #[test]
    fn les_lignes_du_solde_ne_sont_pas_des_primes_anonymes() {
        for (code, attendu) in LIBELLES_SORTIE {
            assert_eq!(libelle(&format!("{PRIME_PREFIXE}{code}")), Some(*attendu));
        }
        assert_eq!(libelle(&format!("{PRIME_PREFIXE}assiduite")), None);
    }
}
