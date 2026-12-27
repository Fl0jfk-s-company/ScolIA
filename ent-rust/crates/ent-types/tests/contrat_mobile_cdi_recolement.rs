//! Contrat mobile « inventaire du CDI » (socle 45, BIB9) : les fixtures `contrat/mobile/cdi_recolement/` lues par les applis
//! (Kotlin et Swift) sont exactement ce que ces types sérialisent. `ENT_ECRIRE_FIXTURES=1` les réécrit.

use chrono::NaiveDate;
use ent_types::cdi_stock::{
    BilanRecolementCdi, LigneRecolementCdi, RecolementCdiDto, ScanRecolementCdi,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use uuid::Uuid;

fn verifier(nom: &str, route: &str, statut: u16, corps: Value) {
    let attendu = json!({ "route": route, "statut": statut, "corps": corps });
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../contrat/mobile/cdi_recolement/{nom}.json"));
    if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
    }
    let lu: Value = serde_json::from_str(
        &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
    )
    .unwrap();
    assert_eq!(lu, attendu, "fixture {nom}");
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

fn campagne(scannes: i64) -> RecolementCdiDto {
    RecolementCdiDto {
        id: id(0x401),
        libelle: "Inventaire de juin".into(),
        localisation_id: Some(id(0x402)),
        ouvert_le: d(2027, 6, 1),
        clos_le: None,
        scannes,
    }
}

fn ligne(n: u128, code: &str, titre: &str) -> LigneRecolementCdi {
    LigneRecolementCdi {
        exemplaire_id: id(n),
        code_barres: code.into(),
        titre: titre.into(),
    }
}

#[test]
fn fixtures_mobiles_identiques_aux_types() {
    let close = RecolementCdiDto {
        id: id(0x403),
        libelle: "Inventaire 2026".into(),
        localisation_id: None,
        ouvert_le: d(2026, 6, 2),
        clos_le: Some(d(2026, 6, 20)),
        scannes: 9,
    };
    verifier(
        "campagnes",
        "GET /cdi/recolements",
        200,
        serde_json::to_value(vec![campagne(3), close]).unwrap(),
    );
    verifier(
        "scan",
        "POST /cdi/recolements/{id}/scans",
        200,
        serde_json::to_value(campagne(4)).unwrap(),
    );
    let bilan = BilanRecolementCdi {
        attendus: 10,
        scannes: 4,
        manquants_total: 7,
        manquants: vec![ligne(0x501, "CDI000001", "Dune")],
        en_pret_mais_presents: vec![ligne(0x502, "CDI000002", "Le Petit Prince")],
        mal_ranges: vec![ligne(0x503, "CDI000003", "Candide")],
        inconnus: vec!["CDI999999".into()],
    };
    verifier(
        "bilan",
        "GET /cdi/recolements/{id}/bilan",
        200,
        serde_json::to_value(bilan).unwrap(),
    );
}

/// Le corps envoyé par les applis se lit avec le type du serveur.
#[test]
fn corps_des_applis_lu_par_le_serveur() {
    let s: ScanRecolementCdi =
        serde_json::from_value(json!({ "code_barres": "CDI000001" })).unwrap();
    assert_eq!(s.code_barres, "CDI000001");
}
