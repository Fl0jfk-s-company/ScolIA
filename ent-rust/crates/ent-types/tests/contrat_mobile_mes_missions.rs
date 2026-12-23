//! Contrat mobile « mes missions et pouvoirs de signature » (personnels, socle 6, P4 et P6) : les fixtures lues par les
//! applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.

use chrono::NaiveDate;
use ent_types::personnels_delegations::HabilitationDto;
use ent_types::personnels_missions::{MissionDto, PerimetreMissionDto};
use std::path::PathBuf;
use uuid::Uuid;

fn fixture(nom: &str) -> serde_json::Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../contrat/mobile/mes_missions/{nom}.json"));
    let v: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
    )
    .unwrap();
    v["corps"].clone()
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0000 + n)
}

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

#[test]
fn missions_identiques_aux_types() {
    let dto = vec![MissionDto {
        id: id(0x301),
        type_id: id(0x305),
        type_code: "professeur_principal".into(),
        type_libelle: "Professeur principal".into(),
        agent_id: id(0x302),
        agent: "Claire Durand".into(),
        annee_id: Some(id(0x303)),
        du: d(2026, 9, 1),
        au: None,
        origine: "nomination".into(),
        perimetres: vec![PerimetreMissionDto {
            nature: "groupe".into(),
            cible_id: Some(id(0x304)),
            discipline_code: None,
        }],
        annulee: false,
        active: true,
        droits_appliques: true,
        avertissements: vec![],
    }];
    assert_eq!(serde_json::to_value(&dto).unwrap(), fixture("missions"));
}

#[test]
fn pouvoirs_de_signature_identiques_aux_types() {
    let dto = vec![HabilitationDto {
        id: id(0x306),
        agent_id: id(0x302),
        agent_nom: Some("Claire Durand".into()),
        documents: vec![
            "attestation_scolarite".into(),
            "certificat_scolarite".into(),
        ],
        du: d(2026, 12, 1),
        au: Some(d(2027, 1, 31)),
        origine: "delegation".into(),
        origine_ref: None,
        formule: Some("Par délégation du chef d'établissement".into()),
        revoquee: false,
        active: true,
    }];
    assert_eq!(
        serde_json::to_value(&dto).unwrap(),
        fixture("pouvoirs_signature")
    );
}
