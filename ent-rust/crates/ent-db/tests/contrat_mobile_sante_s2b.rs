//! Contrat mobile « famille et remise » (socle 34, S2b) : les fixtures `contrat/mobile/sante_famille/` lues par les applis
//! (Kotlin et Swift) sont exactement ce que les types du serveur sérialisent. Données fictives, aucune base.
//! `ENT_ECRIRE_FIXTURES=1` les réécrit.

use chrono::{DateTime, TimeZone, Utc};
use ent_db::sante_s2::MouvementVue;
use ent_db::sante_s2b::{
    AccordMajeur, AppelFamille, AppelVue, FamilleVue, Joignable, PersonneInterdite, Presentation,
    PresentationRefusee, Remise, CONSIGNE_DIRECTION,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use uuid::Uuid;

fn verifier(nom: &str, route: &str, statut: u16, corps: Value) {
    let attendu = json!({ "route": route, "statut": statut, "corps": corps });
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../contrat/mobile/sante_famille/{nom}.json"));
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

fn h(heure: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2027, 3, 8, heure, minute, 0).unwrap()
}

fn appel(personne: Option<u128>, resultat: &str, minute: u32) -> AppelVue {
    AppelVue {
        personne_id: personne.map(id),
        resultat: resultat.into(),
        appele_le: h(9, minute),
    }
}

fn vue(appels: Vec<AppelVue>) -> FamilleVue {
    FamilleVue {
        mouvement_id: id(1),
        eleve_id: id(0x65),
        majeur: false,
        interne_ce_soir: false,
        confidentiel: false,
        joignables: vec![
            Joignable {
                personne_id: id(0x201),
                nom: "MARTIN Anne".into(),
                relation: "mère".into(),
                titulaire: true,
                telephone: Some("06 39 98 00 01".into()),
                telephone_2: Some("02 61 91 00 01".into()),
                peut_recuperer: true,
            },
            Joignable {
                personne_id: id(0x202),
                nom: "PETIT Luc".into(),
                relation: "voisin".into(),
                titulaire: false,
                telephone: None,
                telephone_2: Some("06 39 98 00 02".into()),
                peut_recuperer: false,
            },
        ],
        interdites: vec![PersonneInterdite {
            personne_id: id(0x203),
            nom: "MARTIN Paul".into(),
        }],
        interdiction_non_nominative: false,
        rappel_demande: appels.iter().any(|a| a.resultat == "rappel_demande"),
        appels,
        presentations_refusees: 0,
        remise: None,
        consigne: None,
    }
}

#[test]
fn fixtures_famille_identiques_aux_types() {
    let manque = || appel(Some(0x201), "messagerie", 20);
    let joint = || appel(Some(0x201), "joint", 25);
    let v = |x: FamilleVue| serde_json::to_value(x).unwrap();
    verifier(
        "famille",
        "GET /sante/mouvements/{id}/famille",
        200,
        v(vue(vec![manque()])),
    );
    verifier(
        "appel",
        "POST /sante/mouvements/{id}/famille/appels",
        200,
        v(vue(vec![manque(), joint()])),
    );
    verifier(
        "rappel",
        "POST /sante/mouvements/{id}/famille/rappel",
        200,
        v(vue(vec![
            manque(),
            joint(),
            appel(None, "rappel_demande", 30),
        ])),
    );
    // `Information` est privé à `ent-api/src/sante_s2b.rs` : un seul booléen.
    verifier(
        "information",
        "POST /sante/mouvements/{id}/famille/information",
        200,
        json!({ "nouvelle": true }),
    );
}

#[test]
fn fixtures_remise_identiques_aux_types() {
    let mouvement = MouvementVue {
        id: id(1),
        eleve_id: id(0x65),
        eleve_nom: "MARTIN Léa".into(),
        classe: Some("6e A".into()),
        origine: "classe".into(),
        urgent: false,
        envoye_le: Some(h(9, 5)),
        arrivee_le: Some(h(9, 10)),
        arrivee_saisie_le: Some(h(9, 10)),
        a_posteriori: false,
        contexte: "journee".into(),
        confidentiel: false,
        repos_jusqua: None,
        issue: Some("domicile".into()),
        issue_le: Some(h(10, 0)),
        secours_numero: None,
        secours_appel_le: None,
        secours_arrivee_le: None,
        mesures: vec![],
        a_valider: false,
        annule: false,
        corrections: 0,
    };
    verifier(
        "remise",
        "POST /sante/mouvements/{id}/remise",
        200,
        serde_json::to_value(mouvement).unwrap(),
    );
    verifier(
        "refus",
        "POST /sante/mouvements/{id}/remise/refus",
        201,
        serde_json::to_value(PresentationRefusee {
            id: id(0x301),
            consigne: CONSIGNE_DIRECTION,
        })
        .unwrap(),
    );
}

/// Les corps envoyés par les applis se lisent avec les types du serveur.
#[test]
fn corps_des_applis_lus_par_le_serveur() {
    let p = id(0x201);
    let a: AppelFamille =
        serde_json::from_value(json!({ "personne_id": p, "resultat": "joint" })).unwrap();
    assert!(!a.accord_majeur);
    let m: AccordMajeur = serde_json::from_value(json!({})).unwrap();
    assert!(!m.accord_majeur);
    let r: Remise = serde_json::from_value(
        json!({ "mode": "famille", "personne_id": p, "piece_controlee": true, "preuve": "remis_a" }),
    )
    .unwrap();
    assert!(r.piece_controlee && r.remis_le.is_none());
    let r: Remise = serde_json::from_value(json!({ "mode": "internat" })).unwrap();
    assert!(r.personne_id.is_none());
    let x: Presentation = serde_json::from_value(json!({ "cause": "inconnue" })).unwrap();
    assert!(x.personne_id.is_none());
}
