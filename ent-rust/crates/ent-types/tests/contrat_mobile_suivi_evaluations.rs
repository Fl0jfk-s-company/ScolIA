//! Contrat mobile « suivi des évaluations » (socle 21, V10 et V11) : les fixtures lues par les applis (Kotlin et Swift)
//! sont exactement ce que ces types sérialisent. Changer un DTO sans régénérer la fixture rend ce test rouge.

use chrono::NaiveDate;
use ent_types::evaluations_v10::{NonPublieeDto, NonPublieesDto};
use ent_types::evaluations_v11::{
    AlerteDto, AlertesCoursDto, EleveCoursAlerteDto, PositionAlertes, RegleAlerte,
};
use std::path::PathBuf;
use uuid::Uuid;

fn fixture(nom: &str) -> serde_json::Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../contrat/mobile/suivi_evaluations/{nom}.json"));
    let v: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
    )
    .unwrap();
    v["corps"].clone()
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0000 + n)
}

#[test]
fn alertes_cours_identique_aux_types() {
    let dto = AlertesCoursDto {
        cours_id: id(0x201),
        cours_libelle: "Mathématiques · 3e A".into(),
        periode_id: id(0x203),
        seuils: PositionAlertes::Normal.seuils(20_000),
        effectif: 24,
        sous_seuil: 1,
        eleves: vec![EleveCoursAlerteDto {
            eleve_id: id(0x202),
            nom: "Martin".into(),
            prenom: "Léa".into(),
            moyenne_cours_m: Some(6_500),
            alertes: vec![AlerteDto {
                regle: RegleAlerte::CoursSousSeuil,
                libelle: "Moyenne du cours sous le seuil".into(),
                faits: vec!["Moyenne du cours : 6,50, sous le seuil de 8,00".into()],
            }],
        }],
        mention: "Ces alertes aident à repérer ; elles ne décident de rien.".into(),
    };
    assert_eq!(
        serde_json::to_value(&dto).unwrap(),
        fixture("alertes_cours")
    );
}

#[test]
fn non_publiees_identique_aux_types() {
    let dto = NonPublieesDto {
        jour: NaiveDate::from_ymd_opt(2026, 12, 19).unwrap(),
        delai_jours: 14,
        evaluations: vec![NonPublieeDto {
            evaluation_id: id(0x204),
            date_eval: NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
            jours: 29,
            cours_id: id(0x201),
            cours_libelle: "Mathématiques · 3e A".into(),
            titre: "Contrôle fonctions".into(),
            resultats_saisis: 22,
            en_cours_de_correction: false,
            publication_programmee: false,
            professeurs: vec![id(0x205)],
        }],
    };
    assert_eq!(serde_json::to_value(&dto).unwrap(), fixture("non_publiees"));
}
