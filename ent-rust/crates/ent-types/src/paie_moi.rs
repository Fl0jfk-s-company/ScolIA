//! Types JSON de l'espace du salarié (socle 49, lot RH-S1) : ses propres échéances et visites, en lecture.
//!
//! Jamais l'avis d'une visite, jamais une preuve ni un identifiant d'autre salarié (R-RH6, §22.2).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Une échéance qui concerne le salarié lui-même.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonEcheanceDto {
    /// `fin_essai`, `fin_cdd`, `visite`, `entretien_parcours`, `bilan_8_ans` ou `titre_sejour`.
    pub nature: String,
    pub le: NaiveDate,
    /// `depassee`, `aujourdhui`, `proche` (30 jours) ou `lointaine`.
    pub niveau: String,
    /// Négatif si l'échéance est dépassée.
    pub jours_restants: i32,
}

/// Une visite du salarié : le motif et les dates, **sans l'avis**.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MaVisiteDto {
    /// `embauche`, `periodique`, `reprise`, `pre_reprise` ou `suivi_renforce`.
    pub motif: String,
    /// `a_demander`, `demandee` ou `realisee`.
    pub etat: String,
    pub prevue_le: Option<NaiveDate>,
    pub realisee_le: Option<NaiveDate>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(nom: &str) -> serde_json::Value {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/paie_moi/{nom}.json"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")))
            .unwrap()
    }

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let e = vec![
            MonEcheanceDto {
                nature: "visite".into(),
                le: d(2026, 12, 1),
                niveau: "depassee".into(),
                jours_restants: -6,
            },
            MonEcheanceDto {
                nature: "fin_essai".into(),
                le: d(2026, 12, 15),
                niveau: "proche".into(),
                jours_restants: 8,
            },
        ];
        assert_eq!(serde_json::to_value(&e).unwrap(), fixture("echeances"));
        let v = vec![
            MaVisiteDto {
                motif: "periodique".into(),
                etat: "demandee".into(),
                prevue_le: Some(d(2026, 12, 20)),
                realisee_le: None,
            },
            MaVisiteDto {
                motif: "embauche".into(),
                etat: "realisee".into(),
                prevue_le: None,
                realisee_le: Some(d(2026, 11, 3)),
            },
        ];
        assert_eq!(serde_json::to_value(&v).unwrap(), fixture("visites"));
    }

    /// Aucun champ d'avis ni d'identifiant dans ce que le salarié reçoit (R-RH6).
    #[test]
    fn pas_d_avis_ni_d_identifiant() {
        let v = serde_json::to_string(&fixture("visites")).unwrap();
        assert!(!v.contains("avis") && !v.contains("\"id\"") && !v.contains("salarie_id"));
        let e = serde_json::to_string(&fixture("echeances")).unwrap();
        assert!(!e.contains("\"id\"") && !e.contains("matricule") && !e.contains("preuve"));
    }

    #[test]
    fn fixture_des_obligations_identique_au_type() {
        let ligne = |type_habilitation: &str, echeance: Option<chrono::NaiveDate>, statut: &str| {
            crate::paie_rh::SituationObligationDto {
                agent_id: uuid::Uuid::from_u128(1),
                nom: "Camille Martin".into(),
                type_habilitation: type_habilitation.into(),
                echeance,
                statut: statut.into(),
            }
        };
        let l = vec![
            ligne(
                "sst",
                chrono::NaiveDate::from_ymd_opt(2027, 1, 10),
                "a_renouveler",
            ),
            ligne("incendie", None, "manquante"),
        ];
        assert_eq!(serde_json::to_value(&l).unwrap(), fixture("obligations"));
    }
}
