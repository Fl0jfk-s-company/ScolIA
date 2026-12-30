//! Contrat mobile « fiches d'urgence hors ligne » (socle 34, S7-min) : les fixtures `contrat/mobile/sante_fiches_sortie/` lues
//! par les applis (Kotlin et Swift) sont exactement ce que les types du serveur sérialisent. Données fictives, aucune base.
//! `ENT_ECRIRE_FIXTURES=1` les réécrit.

use chrono::{NaiveDate, TimeZone, Utc};
use ent_db::sante_s2b::Joignable;
use ent_db::sante_s2c::{
    ConsigneVue, FicheUrgenceV2, TrousseCourte, CONDUITE_DANS_LA_TROUSSE, CONSIGNE_GENERALE,
    NUMEROS_URGENCE,
};
use ent_db::sante_s7::{FichesHorsLigne, RecapSortie, NOTE_PAYS_VERIFIER};
use ent_db::sante_s7_pays::numeros;
use serde_json::{json, Value};
use std::path::PathBuf;
use uuid::Uuid;

fn verifier(nom: &str, route: &str, corps: Value) {
    let attendu = json!({ "route": route, "statut": 200, "corps": corps });
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../contrat/mobile/sante_fiches_sortie/{nom}.json"
    ));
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

fn jour(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

fn fiche() -> FicheUrgenceV2 {
    FicheUrgenceV2 {
        eleve_id: id(0x65),
        nom: "MARTIN".into(),
        prenom: "Léa".into(),
        classe: Some("6e A".into()),
        date_naissance: Some(jour(2015, 3, 5)),
        contexte: "sortie".into(),
        niveau: "minimale",
        joignables: vec![Joignable {
            personne_id: id(0x201),
            nom: "MARTIN Anne".into(),
            relation: "mère".into(),
            titulaire: true,
            telephone: Some("06 39 98 00 01".into()),
            telephone_2: Some("02 61 91 00 01".into()),
            peut_recuperer: true,
        }],
        consignes: vec![ConsigneVue {
            id: id(0x401),
            eleve_id: id(0x65),
            code: "sortie_avec_trousse".into(),
            libelle: "Sortie avec la trousse",
            audiences: vec!["sorties".into()],
            du: jour(2027, 1, 4),
            au: None,
            source: None,
            motif_manuelle: None,
            retire_le: None,
        }],
        trousses: vec![TrousseCourte {
            id: id(0x501),
            eleve_id: Some(id(0x65)),
            lieu: "Sac de l'encadrant".into(),
            portee_par_eleve: false,
            conservation: "ambiante".into(),
            etat: "sortie".into(),
            peremption: Some(jour(2027, 9, 30)),
        }],
        conduite_a_tenir: Some(CONDUITE_DANS_LA_TROUSSE),
        consigne_direction: None,
        soins_suspendus: None,
        adultes_formes: vec!["DURAND Marc".into()],
        numeros: &NUMEROS_URGENCE,
        consigne_generale: CONSIGNE_GENERALE,
        filigrane: "Fiche confidentielle, Julie Bernard, 08/04/2027 07:30".into(),
    }
}

#[test]
fn fixtures_identiques_aux_types() {
    let fiches = FichesHorsLigne {
        sortie_id: id(1),
        titre: "Voyage à Marrakech".into(),
        efface_apres: Utc.with_ymd_and_hms(2027, 4, 11, 18, 0, 0).unwrap(),
        note_pays: Some(NOTE_PAYS_VERIFIER),
        numeros_pays: numeros("Maroc"),
        fiches: vec![fiche()],
    };
    verifier(
        "fiches",
        "POST /sante/sorties/{id}/fiches-hors-ligne",
        serde_json::to_value(fiches).unwrap(),
    );
    let volet = RecapSortie {
        sortie_id: id(1),
        titre: "Voyage à Marrakech".into(),
        forme: "voyage".into(),
        participants: 1,
        en_attente_direction: 0,
        trousses: vec![],
        consignes: vec![],
        alertes: vec![],
        premiers_secours: vec![],
        numeros_pays: None,
        volet_clos: true,
    };
    verifier(
        "volet",
        "GET /sante/sorties/{id}/recapitulatif",
        serde_json::to_value(volet).unwrap(),
    );
}
