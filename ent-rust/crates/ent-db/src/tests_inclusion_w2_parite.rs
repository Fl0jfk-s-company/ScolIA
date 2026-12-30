//! Socle 35, web W2 : parité entre les DTO serveur (`Serialize`) et les DTO du web (`ent-types::inclusion`).
//! Sans base : on sérialise le type serveur et on le relit comme le web le fera.

use crate::inclusion_in3b::{EleveAmenage, MesureServie};
use crate::inclusion_in4a::{MonAccompagne, NoteVue, PlageVue, NOTE_MAX};
use chrono::{NaiveTime, TimeZone, Utc};
use ent_types::inclusion as web;
use uuid::Uuid;

#[test]
fn w2_eleve_amenage_se_relit_cote_web() {
    let s = EleveAmenage {
        eleve_id: Uuid::from_u128(1),
        nom: "Potter".into(),
        prenom: "Harry".into(),
        classe: Some("5B".into()),
        mesures: vec![MesureServie {
            code: "tiers_temps".into(),
            libelle: "Tiers-temps".into(),
        }],
        lu: false,
    };
    let w: web::EleveAmenageDto =
        serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(w.eleve_id, s.eleve_id);
    assert_eq!((w.nom.as_str(), w.prenom.as_str()), ("Potter", "Harry"));
    assert_eq!(w.classe.as_deref(), Some("5B"));
    assert_eq!(
        w.mesures,
        vec![web::MesureServieDto {
            code: "tiers_temps".into(),
            libelle: "Tiers-temps".into()
        }]
    );
    assert!(!w.lu);
    // Sans classe : `null` se lit.
    let sans = EleveAmenage { classe: None, ..s };
    let w: web::EleveAmenageDto =
        serde_json::from_value(serde_json::to_value(&sans).unwrap()).unwrap();
    assert_eq!(w.classe, None);
}

#[test]
fn w2_accompagne_et_note_se_relisent_cote_web() {
    let debut = NaiveTime::from_hms_opt(8, 0, 0).unwrap();
    let fin = NaiveTime::from_hms_opt(10, 5, 0).unwrap();
    let s = MonAccompagne {
        accompagnement_id: Uuid::from_u128(2),
        eleve_id: Uuid::from_u128(3),
        nom: "Granger".into(),
        prenom: "Hermione".into(),
        type_accompagnement: "individuelle".into(),
        plages: vec![PlageVue {
            nature: "cours".into(),
            jour_semaine: 1,
            debut,
            fin,
        }],
        mesures: vec![MesureServie {
            code: "c".into(),
            libelle: "L".into(),
        }],
    };
    let w: web::MonAccompagneDto =
        serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(
        w.plages,
        vec![web::PlageDto {
            nature: "cours".into(),
            jour_semaine: 1,
            debut,
            fin
        }]
    );
    assert_eq!(w.type_accompagnement, "individuelle");
    assert_eq!(w.mesures.len(), 1);

    let n = NoteVue {
        id: Uuid::from_u128(4),
        cree_le: Utc.with_ymd_and_hms(2026, 12, 10, 9, 0, 0).unwrap(),
        texte: "Il aime les consignes écrites.".into(),
    };
    let w: web::NoteAccompagnementDto =
        serde_json::from_value(serde_json::to_value(&n).unwrap()).unwrap();
    assert_eq!(
        (w.id, w.cree_le, w.texte.as_str()),
        (n.id, n.cree_le, n.texte.as_str())
    );
}

/// Les corps envoyés par le web sont lus par le serveur (mêmes noms de champs) et la borne des notes est la même.
#[test]
fn w2_corps_du_web_lus_par_le_serveur_et_borne_des_notes() {
    let id = Uuid::from_u128(5);
    let corps = serde_json::to_value(web::AccuserLectureDto { eleve_id: id }).unwrap();
    let lu: crate::inclusion_in3b::AccuserLecture = serde_json::from_value(corps).unwrap();
    assert_eq!(lu.eleve_id, id);
    let corps = serde_json::to_value(web::NouvelleNoteDto { texte: "ok".into() }).unwrap();
    let lu: crate::inclusion_in4a::NouvelleNote = serde_json::from_value(corps).unwrap();
    assert_eq!(lu.texte, "ok");
    assert_eq!(NOTE_MAX, web::NOTE_ACCOMPAGNEMENT_MAX);
}

#[test]
fn w2b_mesure_et_convocation_se_relisent_cote_web() {
    use crate::inclusion_in11b::MaMesure;
    use crate::inclusion_in5a::{DecisionVue, MaConvocation};
    use crate::inclusion_in8d::ModeleVue;

    let m = MaMesure {
        code: "tiers_temps".into(),
        libelle: "Tiers-temps".into(),
        explication: "Tu as plus de temps.".into(),
        avis: Some("aide".into()),
    };
    let w: web::MaMesureDto = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
    assert_eq!(
        (w.code.as_str(), w.avis.as_deref()),
        ("tiers_temps", Some("aide"))
    );
    let sans = MaMesure { avis: None, ..m };
    let w: web::MaMesureDto = serde_json::from_value(serde_json::to_value(&sans).unwrap()).unwrap();
    assert_eq!(w.avis, None);

    let valide_le = Utc.with_ymd_and_hms(2026, 12, 1, 8, 0, 0).unwrap();
    let c = MaConvocation {
        reunion_id: Uuid::from_u128(6),
        eleve_id: Uuid::from_u128(7),
        nom: "Potter".into(),
        prenom: "Harry".into(),
        nature: "ess".into(),
        jour: chrono::NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(),
        heure: Some(NaiveTime::from_hms_opt(17, 30, 0).unwrap()),
        lieu: Some("Salle 12".into()),
        statut: "planifiee".into(),
        qualite: "famille".into(),
        releve: Some(vec![DecisionVue {
            decision: "mesure_ajoutee".into(),
            mesure_code: Some("tiers_temps".into()),
            mesure_libelle: Some("Tiers-temps".into()),
        }]),
        modele_traduit: Some(ModeleVue {
            id: Uuid::from_u128(8),
            code: "convocation_reunion".into(),
            langue: "ar".into(),
            version: 2,
            texte: "نص".into(),
            valide_le,
        }),
    };
    let w: web::MaConvocationDto =
        serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
    assert_eq!(
        (w.nature.as_str(), w.statut.as_str(), w.qualite.as_str()),
        ("ess", "planifiee", "famille")
    );
    assert_eq!(w.heure, c.heure);
    assert_eq!(w.releve.as_ref().map(Vec::len), Some(1));
    assert_eq!(
        w.modele_traduit
            .as_ref()
            .map(|m| (m.langue.as_str(), m.version)),
        Some(("ar", 2))
    );
    // Sans relevé ni modèle (champs omis ou nuls) : le web se relit aussi.
    let nu = MaConvocation {
        releve: None,
        modele_traduit: None,
        heure: None,
        lieu: None,
        ..c
    };
    let w: web::MaConvocationDto =
        serde_json::from_value(serde_json::to_value(&nu).unwrap()).unwrap();
    assert!(
        w.releve.is_none() && w.modele_traduit.is_none() && w.heure.is_none() && w.lieu.is_none()
    );
}

#[test]
fn w2b_avis_et_corps_du_web() {
    assert_eq!(crate::inclusion_in11b::AVIS, web::AVIS_ELEVE);
    let corps = serde_json::to_value(web::DonnerRetourDto {
        eleve_id: Uuid::from_u128(9),
        code: "tiers_temps".into(),
        avis: "gene".into(),
    })
    .unwrap();
    let lu: crate::inclusion_in11b::DonnerRetour = serde_json::from_value(corps).unwrap();
    assert_eq!(
        (lu.eleve_id, lu.code.as_str(), lu.avis.as_str()),
        (Uuid::from_u128(9), "tiers_temps", "gene")
    );
}
