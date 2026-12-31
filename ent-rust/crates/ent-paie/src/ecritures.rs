//! Écritures comptables de la paie (socle 49, RH19b, vers le socle 48) : fonctions pures, entiers seulement.
//!
//! Le schéma des comptes est celui, usuel, du plan comptable général pour la paie ; il est PARAMÉTRABLE par établissement et reste
//! À CONFIRMER par l'expert-comptable : les numéros ci-dessous sont des valeurs par défaut de schéma, pas des règles. Les écritures ne
//! sont jamais validées ici : elles ne servent qu'à préparer un brouillon dans la comptabilité.

use crate::catalogue as rub;

/// Rôles de compte du schéma, avec le compte par défaut (6 chiffres comme le plan de l'entité) et le libellé.
pub const ROLES: &[(&str, &str, &str)] = &[
    (
        "charge_remuneration",
        "641000",
        "Rémunérations du personnel",
    ),
    (
        "charge_cotisations",
        "645000",
        "Charges de sécurité sociale",
    ),
    (
        "charge_autres",
        "647000",
        "Autres charges sociales (prévoyance, santé)",
    ),
    (
        "charge_mobilite",
        "633100",
        "Versement mobilité",
    ),
    ("charge_fnal", "633200", "Allocation logement (FNAL)"),
    (
        "charge_formation",
        "633300",
        "Formation professionnelle continue",
    ),
    ("dette_net", "421000", "Personnel, rémunérations dues"),
    ("dette_acomptes", "425000", "Personnel, avances et acomptes"),
    ("dette_saisies", "427000", "Personnel, oppositions"),
    ("dette_urssaf", "431000", "Sécurité sociale"),
    (
        "dette_autres_organismes",
        "437000",
        "Autres organismes sociaux",
    ),
    ("dette_pas", "442100", "Prélèvement à la source"),
    (
        "provision_cp_charge_remuneration",
        "641200",
        "Congés payés (charge)",
    ),
    (
        "provision_cp_charge_cotisations",
        "645100",
        "Charges sur congés payés (charge)",
    ),
    (
        "provision_cp_dette_remuneration",
        "428200",
        "Dettes provisionnées pour congés payés",
    ),
    (
        "provision_cp_dette_charges",
        "438200",
        "Charges sociales sur congés payés",
    ),
];

pub fn role_connu(code: &str) -> bool {
    ROLES.iter().any(|r| r.0 == code)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneEcriture {
    pub role: &'static str,
    pub compte: String,
    pub libelle: String,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Organisme {
    Urssaf,
    Autres,
}

/// Organisme créancier d'une rubrique de cotisation : URSSAF (431) ou autres organismes (437) ; hors liste, « autres ».
fn organisme(rubrique: &str) -> Organisme {
    match rubrique {
        rub::MALADIE
        | rub::VIEILLESSE_PLAFONNEE
        | rub::VIEILLESSE_DEPLAFONNEE
        | rub::ALLOCATIONS_FAMILIALES
        | rub::AT_MP
        | rub::FNAL
        | rub::CSA
        | rub::VERSEMENT_MOBILITE
        | rub::FORMATION
        | rub::DIALOGUE_SOCIAL
        | rub::CPF_CDD
        | rub::CONTRIBUTION_RUPTURE
        | rub::CSG_DEDUCTIBLE
        | rub::CSG_NON_DEDUCTIBLE
        | rub::CRDS
        | rub::RGDU
        | rub::REDUCTION_HS_SAL
        // Assurance chômage et AGS : recouvrées par l'Urssaf.
        | rub::CHOMAGE
        | rub::AGS => Organisme::Urssaf,
        _ => Organisme::Autres,
    }
}

/// Vrai pour la part patronale à classer en « autres charges sociales » (prévoyance, complémentaire santé).
fn charge_autres(rubrique: &str) -> bool {
    matches!(rubrique, rub::PREVOYANCE | rub::MUTUELLE)
}

/// Rôle de charge d'une part patronale. Versement mobilité, FNAL et formation sont des « impôts, taxes et versements assimilés
/// sur rémunérations » (plan comptable général, comptes 6331 à 6333), pas des charges de sécurité sociale ; la dette reste due à
/// l'URSSAF qui les recouvre.
fn role_charge(rubrique: &str) -> usize {
    match rubrique {
        _ if charge_autres(rubrique) => 1,
        rub::VERSEMENT_MOBILITE => 2,
        rub::FNAL => 3,
        rub::FORMATION | rub::CPF_CDD => 4,
        _ => 0,
    }
}

/// Les rôles de charge patronale, dans l'ordre des indices de `role_charge`.
const CHARGES: [(&str, &str); 5] = [
    ("charge_cotisations", "Cotisations patronales"),
    ("charge_autres", "Prévoyance et santé, part patronale"),
    ("charge_mobilite", "Versement mobilité"),
    ("charge_fnal", "FNAL"),
    ("charge_formation", "Formation professionnelle"),
];

/// Part de la réduction générale imputée à la retraite complémentaire (Agirc-Arrco, FAQ « réduction générale 2026 ») :
/// montant global moins la part URSSAF, elle-même au prorata des taux URSSAF dans le total des taux. `reduction` et le résultat
/// sont positifs ; `taux_retraite_pm` est le taux patronal de retraite complémentaire et CEG, `taux_total_pm` le coefficient
/// maximal (Tmin + Tdelta).
pub fn part_retraite_reduction(reduction: i64, taux_retraite_pm: i64, taux_total_pm: i64) -> i64 {
    if reduction <= 0 || taux_total_pm <= 0 || !(0..=taux_total_pm).contains(&taux_retraite_pm) {
        return 0;
    }
    let urssaf = (i128::from(reduction) * i128::from(taux_total_pm - taux_retraite_pm)
        + i128::from(taux_total_pm / 2))
        / i128::from(taux_total_pm);
    reduction - urssaf as i64
}

/// Une ligne du journal : (rubrique, nature, montant salarié, montant employeur).
pub type LigneJournal<'a> = (&'a str, &'a str, i64, i64);

/// Libellés des deux lignes qui disent le net et l'impôt (masquées à qui n'établit pas la paie).
pub const LIBELLE_NET: &str = "Salaires nets à payer";
pub const LIBELLE_PAS: &str = "Prélèvement à la source";

/// Écriture de paie d'un journal : lignes regroupées par compte, et écart (débits − crédits, 0 si équilibrée).
/// `compte(role)` donne le compte du schéma ; `net_a_payer` et `pas` viennent des totaux des bulletins ; `reduction_retraite` est la
/// part de la réduction générale qui diminue la dette envers la retraite complémentaire (voir `part_retraite_reduction`).
pub fn ecriture_paie(
    lignes: &[LigneJournal<'_>],
    net_a_payer: i64,
    pas: i64,
    reduction_retraite: i64,
    compte: &dyn Fn(&str) -> String,
) -> (Vec<LigneEcriture>, i64) {
    let mut remuneration = 0i64;
    let mut charges = [0i64; 5];
    // La réduction générale est d'abord tout entière sur l'URSSAF, puis la part retraite est reportée.
    let mut dette_urssaf = reduction_retraite;
    let mut dette_autres = -reduction_retraite;
    let mut acomptes = 0i64;
    let mut saisies = 0i64;
    for (r, nature, sal, pat) in lignes {
        match *nature {
            "gain" | "non_soumis" => remuneration += sal,
            "cotisation" | "reduction" => {
                charges[role_charge(r)] += pat;
                let d = sal + pat;
                match organisme(r) {
                    Organisme::Urssaf => dette_urssaf += d,
                    Organisme::Autres => dette_autres += d,
                }
            }
            "retenue" => match *r {
                rub::ACOMPTE => acomptes += sal,
                rub::SAISIE => saisies += sal,
                rub::PAS => {}
                // Reprise des avantages en nature : contrepartie de l'avantage inclus dans les gains.
                _ => remuneration -= sal,
            },
            _ => {}
        }
    }
    let mut v: Vec<LigneEcriture> = Vec::new();
    let mut poser = |role: &'static str, libelle: &str, debit: i64, credit: i64| {
        if debit != 0 || credit != 0 {
            v.push(LigneEcriture {
                role,
                compte: compte(role),
                libelle: libelle.to_string(),
                debit_centimes: debit.max(0) + (-credit).max(0),
                credit_centimes: credit.max(0) + (-debit).max(0),
            });
        }
    };
    poser(
        "charge_remuneration",
        "Rémunérations brutes",
        remuneration,
        0,
    );
    for ((role, libelle), montant) in CHARGES.into_iter().zip(charges) {
        poser(role, libelle, montant, 0);
    }
    poser("dette_net", LIBELLE_NET, 0, net_a_payer);
    poser("dette_acomptes", "Acomptes retenus", 0, acomptes);
    poser("dette_saisies", "Saisies sur salaire", 0, saisies);
    poser("dette_pas", LIBELLE_PAS, 0, pas);
    poser("dette_urssaf", "URSSAF, CSG et CRDS", 0, dette_urssaf);
    poser(
        "dette_autres_organismes",
        "Retraite complémentaire, prévoyance, santé",
        0,
        dette_autres,
    );
    let d: i64 = v.iter().map(|l| l.debit_centimes).sum();
    let c: i64 = v.iter().map(|l| l.credit_centimes).sum();
    (v, d - c)
}

/// Écriture de variation de la provision de congés payés : (indemnités, charges) de la provision courante moins la précédente.
/// Une variation négative est une reprise (débit de la dette, crédit de la charge).
pub fn ecriture_provision(
    indemnites: i64,
    charges: i64,
    indemnites_precedentes: i64,
    charges_precedentes: i64,
    compte: &dyn Fn(&str) -> String,
) -> Vec<LigneEcriture> {
    let di = indemnites - indemnites_precedentes;
    let dc = charges - charges_precedentes;
    let mut v = Vec::new();
    let mut paire =
        |role_charge: &'static str, role_dette: &'static str, libelle: &str, delta: i64| {
            if delta != 0 {
                let (d, c) = if delta > 0 { (delta, 0) } else { (0, -delta) };
                v.push(LigneEcriture {
                    role: role_charge,
                    compte: compte(role_charge),
                    libelle: libelle.to_string(),
                    debit_centimes: d,
                    credit_centimes: c,
                });
                v.push(LigneEcriture {
                    role: role_dette,
                    compte: compte(role_dette),
                    libelle: libelle.to_string(),
                    debit_centimes: c,
                    credit_centimes: d,
                });
            }
        };
    paire(
        "provision_cp_charge_remuneration",
        "provision_cp_dette_remuneration",
        "Provision de congés payés",
        di,
    );
    paire(
        "provision_cp_charge_cotisations",
        "provision_cp_dette_charges",
        "Provision de charges sur congés payés",
        dc,
    );
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaut(role: &str) -> String {
        ROLES
            .iter()
            .find(|r| r.0 == role)
            .map(|r| r.1.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn paie_equilibree() {
        // Gains 2 000, cotisation URSSAF 100 sal + 300 pat, retraite 80 sal + 120 pat, mutuelle 20 sal + 20 pat,
        // réduction -50 pat (URSSAF), acompte 100, PAS 50 : net = 2 000 - 100 - 80 - 20 - 100 - 50 = 1 650.
        let l = [
            ("salaire_base", "gain", 200_000, 0),
            (
                "maladie_maternite_invalidite_deces",
                "cotisation",
                10_000,
                30_000,
            ),
            ("retraite_complementaire_t1", "cotisation", 8_000, 12_000),
            ("mutuelle", "cotisation", 2_000, 2_000),
            ("reduction_generale", "reduction", 0, -5_000),
            ("acompte", "retenue", 10_000, 0),
            ("prelevement_source", "retenue", 5_000, 0),
        ];
        let (v, ecart) = ecriture_paie(&l, 165_000, 5_000, 0, &defaut);
        assert_eq!(ecart, 0, "{v:?}");
        let get = |role: &str| v.iter().find(|x| x.role == role).cloned().unwrap();
        assert_eq!(get("charge_remuneration").debit_centimes, 200_000);
        assert_eq!(
            get("charge_cotisations").debit_centimes,
            30_000 + 12_000 - 5_000
        );
        assert_eq!(get("charge_autres").debit_centimes, 2_000);
        assert_eq!(get("dette_urssaf").credit_centimes, 10_000 + 30_000 - 5_000);
        assert_eq!(
            get("dette_autres_organismes").credit_centimes,
            8_000 + 12_000 + 2_000 + 2_000
        );
        assert_eq!(get("dette_net").compte, "421000");
    }

    #[test]
    fn chomage_et_ags_dus_a_l_urssaf() {
        let l = [
            ("salaire_base", "gain", 100_000, 0),
            ("assurance_chomage", "cotisation", 0, 4_000),
            ("ags", "cotisation", 0, 250),
        ];
        let (v, ecart) = ecriture_paie(&l, 100_000, 0, 0, &defaut);
        assert_eq!(ecart, 0);
        let u = v.iter().find(|x| x.role == "dette_urssaf").unwrap();
        assert_eq!(u.credit_centimes, 4_250);
        assert!(!v.iter().any(|x| x.role == "dette_autres_organismes"));
    }

    #[test]
    fn fnal_mobilite_formation_en_comptes_633_et_reduction_ventilee() {
        // 2 000 de brut ; réduction de 398,10 dont la part retraite est au taux 6,01 sur 39,81 = 60,10.
        let part = part_retraite_reduction(39_810, 60_100, 398_100);
        assert_eq!(part, 6_010);
        assert_eq!(part_retraite_reduction(39_810, 500_000, 398_100), 0);
        let l = [
            ("salaire_base", "gain", 200_000, 0),
            ("fnal", "cotisation", 0, 200),
            ("versement_mobilite", "cotisation", 0, 3_000),
            ("formation_professionnelle", "cotisation", 0, 1_100),
            ("cpf_cdd", "cotisation", 0, 2_000),
            ("maladie_maternite_invalidite_deces", "cotisation", 0, 40_000),
            ("retraite_complementaire_t1", "cotisation", 0, 12_000),
            ("reduction_generale", "reduction", 0, -39_810),
        ];
        let (v, ecart) = ecriture_paie(&l, 200_000, 0, part, &defaut);
        assert_eq!(ecart, 0, "{v:?}");
        let get = |role: &str| v.iter().find(|x| x.role == role).cloned().unwrap();
        assert_eq!(get("charge_fnal").compte, "633200");
        assert_eq!(get("charge_fnal").debit_centimes, 200);
        assert_eq!(get("charge_mobilite").debit_centimes, 3_000);
        assert_eq!(get("charge_formation").debit_centimes, 3_100);
        assert_eq!(get("charge_cotisations").debit_centimes, 40_000 + 12_000 - 39_810);
        assert_eq!(
            get("dette_autres_organismes").credit_centimes,
            12_000 - 6_010
        );
        assert_eq!(
            get("dette_urssaf").credit_centimes,
            200 + 3_000 + 1_100 + 2_000 + 40_000 - (39_810 - 6_010)
        );
    }

    #[test]
    fn ecart_signale() {
        let l = [("salaire_base", "gain", 100_000, 0)];
        let (_, ecart) = ecriture_paie(&l, 90_000, 0, 0, &defaut);
        assert_eq!(ecart, 10_000);
    }

    #[test]
    fn provision_variation_et_reprise() {
        let v = ecriture_provision(10_000, 4_000, 0, 0, &defaut);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].debit_centimes, 10_000);
        assert_eq!(v[1].credit_centimes, 10_000);
        let v = ecriture_provision(10_000, 4_000, 12_000, 4_000, &defaut);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].credit_centimes, 2_000);
        assert_eq!(v[1].debit_centimes, 2_000);
        assert!(ecriture_provision(1, 1, 1, 1, &defaut).is_empty());
    }
}
