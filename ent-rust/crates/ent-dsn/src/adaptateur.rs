//! Adaptateur RH17b : d'un bulletin calculé par `ent-paie` aux éléments individuels de la DSN (bases, cotisations, versement,
//! rémunérations), puis agrégation par organisme. Pure, sans table : la correspondance rubrique → code de cotisation DSN et organisme
//! est un **paramétrage** (CTP URSSAF, retraite complémentaire, prévoyance : §34.6), jamais une valeur du code.
//!
//! Règle de sûreté : une ligne de cotisation ou de réduction **sans correspondance** fait échouer l'adaptation, en listant toutes les
//! rubriques manquantes ; rien n'est omis en silence.

use crate::date::Date;
use crate::types::*;
use ent_paie::types::{Bulletin, Nature};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Salariale,
    Patronale,
}

/// Une rubrique du bulletin peut alimenter plusieurs codes de cotisation (part salariale et part patronale ont des codes distincts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correspondance {
    pub rubrique: String,
    pub part: Part,
    pub code_cotisation: String,
    pub organisme: String,
    /// Qualifiant d'assiette du bordereau (`S21.G00.23.002`), selon la table de la norme [NV].
    pub qualifiant_assiette: String,
}

/// Ce que l'établissement connaît d'un organisme destinataire.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Coordonnees {
    pub bic: Option<String>,
    pub iban: Option<String>,
    /// Entité d'affectation des opérations (`S21.G00.20.002`).
    pub entite_affectation: Option<String>,
}

/// Codes des bases assujetties (table de la norme [NV]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodesBases {
    pub brute_plafonnee: String,
    pub brute_deplafonnee: String,
    pub assiette_csg: String,
}

impl Default for CodesBases {
    fn default() -> Self {
        CodesBases {
            brute_plafonnee: "02".into(),
            brute_deplafonnee: "03".into(),
            assiette_csg: "04".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elements {
    pub bases: Vec<Base>,
    pub cotisations: Vec<CotisationIndividuelle>,
    pub versement: Versement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurAdaptation {
    /// Rubriques de cotisation ou de réduction sans correspondance, triées et sans doublon.
    RubriquesNonParametrees(Vec<String>),
    /// Le bulletin ne correspond pas au mois déclaré.
    MoisIncoherent,
}

/// Taux du bulletin (millionièmes) en centièmes de pour cent : 73 000 → 730 (7,30 %).
fn taux_dsn(pm: Option<i64>) -> Option<i64> {
    pm.map(|t| t / 100)
}

/// Adapte un bulletin du mois `(annee, mois)` payé le `date_paiement` pour le contrat `contrat`. `type_taux_pas` dit d'où vient
/// le taux du prélèvement à la source (`S21.G00.50.007`, table de la norme [NV]) : le bulletin ne le porte pas.
#[allow(clippy::too_many_arguments)] // données du mois et paramétrage de l'établissement, sans état commun
pub fn adapter_bulletin(
    b: &Bulletin,
    contrat: &str,
    annee: i32,
    mois: u8,
    date_paiement: Date,
    correspondances: &[Correspondance],
    codes: &CodesBases,
    type_taux_pas: &str,
) -> Result<Elements, ErreurAdaptation> {
    if b.periode.annee != annee || b.periode.mois != u32::from(mois) {
        return Err(ErreurAdaptation::MoisIncoherent);
    }
    let debut = Date::new(annee, mois, 1).ok_or(ErreurAdaptation::MoisIncoherent)?;
    let fin = debut.dernier_jour_du_mois();
    let mut manquantes = Vec::new();
    let mut cotisations = Vec::new();
    for l in &b.lignes {
        if !matches!(l.nature, Nature::Cotisation | Nature::Reduction) {
            continue;
        }
        let mut trouve = false;
        for c in correspondances.iter().filter(|c| c.rubrique == l.rubrique) {
            trouve = true;
            let (montant, taux) = match c.part {
                Part::Salariale => (l.montant_sal_centimes, taux_dsn(l.taux_sal_pm)),
                Part::Patronale => (l.montant_pat_centimes, taux_dsn(l.taux_pat_pm)),
            };
            // une part nulle sans taux n'est pas déclarée (ex. cotisation purement patronale)
            if montant == 0 && taux.is_none() {
                continue;
            }
            cotisations.push(CotisationIndividuelle {
                code: c.code_cotisation.clone(),
                organisme: c.organisme.clone(),
                assiette_centimes: l.base_centimes,
                montant_centimes: montant,
                taux_centiemes: taux,
                contrat: contrat.to_string(),
            });
        }
        // Une part non nulle sans correspondance serait omise en silence : la rubrique est signalée comme manquante.
        let part_couverte = |part: Part, montant: i64| {
            montant == 0
                || correspondances
                    .iter()
                    .any(|c| c.rubrique == l.rubrique && c.part == part)
        };
        if !trouve
            || !part_couverte(Part::Salariale, l.montant_sal_centimes)
            || !part_couverte(Part::Patronale, l.montant_pat_centimes)
        {
            manquantes.push(l.rubrique.clone());
        }
    }
    if !manquantes.is_empty() {
        manquantes.sort();
        manquantes.dedup();
        return Err(ErreurAdaptation::RubriquesNonParametrees(manquantes));
    }
    let base = |code: &str, montant: i64| Base {
        code: code.to_string(),
        debut,
        fin,
        montant_centimes: montant,
        contrat: contrat.to_string(),
    };
    let bases = vec![
        base(&codes.brute_plafonnee, b.assiette_plafonnee_centimes),
        base(&codes.brute_deplafonnee, b.brut_centimes),
        base(&codes.assiette_csg, b.csg_crds_assiette_centimes),
    ];
    let mut remunerations = vec![Remuneration {
        debut,
        fin,
        contrat: contrat.to_string(),
        type_code: "001".into(),
        montant_centimes: b.brut_centimes,
    }];
    if b.heures_remunerees_centiemes > 0 {
        remunerations.push(Remuneration {
            debut,
            fin,
            contrat: contrat.to_string(),
            type_code: "002".into(),
            montant_centimes: b.heures_remunerees_centiemes,
        });
    }
    Ok(Elements {
        bases,
        cotisations,
        versement: Versement {
            date: date_paiement,
            net_fiscal_centimes: b.net_imposable_centimes,
            net_verse_centimes: b.net_a_payer_centimes,
            remunerations,
            // Toujours déclaré, même à taux nul : un prélèvement omis ne serait signalé par personne.
            pas: Some(Pas {
                taux_centiemes: b.pas_taux_pm / 100,
                type_taux: type_taux_pas.to_string(),
                montant_centimes: b.pas_centimes,
            }),
        },
    })
}

/// Agrège les cotisations individuelles par organisme et code : un bordereau par organisme et par mois, versement = somme des
/// bordereaux (garantit les contrôles d'égalité de `controler_declaration`). Les taux ne sont pas agrégés (ils peuvent différer).
pub fn agreger_organismes(
    individus: &[Individu],
    annee: i32,
    mois: u8,
    coordonnees: &BTreeMap<String, Coordonnees>,
    correspondances: &[Correspondance],
) -> Vec<Organisme> {
    let Some(debut) = Date::new(annee, mois, 1) else {
        return Vec::new();
    };
    let fin = debut.dernier_jour_du_mois();
    // (organisme, code) → (assiette, montant)
    let mut cumul: BTreeMap<(String, String), (i64, i64)> = BTreeMap::new();
    for i in individus {
        for k in &i.cotisations {
            let e = cumul
                .entry((k.organisme.clone(), k.code.clone()))
                .or_insert((0, 0));
            e.0 = e.0.saturating_add(k.assiette_centimes);
            e.1 = e.1.saturating_add(k.montant_centimes);
        }
    }
    let mut par_organisme: BTreeMap<String, Vec<CotisationAgregee>> = BTreeMap::new();
    for ((o, code), (assiette, montant)) in cumul {
        let qualifiant_assiette = correspondances
            .iter()
            .find(|c| c.organisme == o && c.code_cotisation == code)
            .map(|c| c.qualifiant_assiette.clone())
            .unwrap_or_default();
        par_organisme.entry(o).or_default().push(CotisationAgregee {
            code,
            qualifiant_assiette,
            assiette_centimes: assiette,
            montant_centimes: montant,
            taux_centiemes: None,
        });
    }
    par_organisme
        .into_iter()
        .map(|(identifiant, cotisations)| {
            let total = cotisations
                .iter()
                .fold(0i64, |a, c| a.saturating_add(c.montant_centimes));
            let c = coordonnees.get(&identifiant).cloned().unwrap_or_default();
            Organisme {
                bordereaux: vec![Bordereau {
                    debut,
                    fin,
                    montant_centimes: total,
                    cotisations,
                }],
                identifiant,
                entite_affectation: c.entite_affectation,
                bic: c.bic,
                iban: c.iban,
                versement_centimes: total,
            }
        })
        .collect()
}
