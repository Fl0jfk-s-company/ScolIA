//! Socle 22, écrans WC2 : parité entre les vues et commandes d'`ent-db` (lots C2 et C3a) et les types du web
//! (`ent-types::competences_suivi`). Sans base : sérialisation seulement.

use chrono::{NaiveDate, Utc};
use ent_types::competences_suivi as t;
use uuid::Uuid;

use crate::competences_c2::{PositionnementVue, Positionner, VersionPositionnement, MOTIFS};
use crate::competences_c3::{Proposition, SyntheseVue, ValiderSynthese};

fn relu<S: serde::Serialize, D: serde::de::DeserializeOwned + serde::Serialize>(v: &S) {
    let avant = serde_json::to_value(v).unwrap();
    let d: D = serde_json::from_value(avant.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&d).unwrap(),
        avant,
        "aucun champ ne se perd"
    );
}

#[test]
fn listes_fermees_alignees_sur_le_serveur() {
    assert_eq!(MOTIFS, t::MOTIFS_ANNULATION);
}

/// Le JSON des vues du serveur se relit dans les types du web, sans perte.
#[test]
fn json_des_vues_relu_par_le_web() {
    let p = PositionnementVue {
        id: Uuid::new_v4(),
        eleve_id: Uuid::new_v4(),
        element_id: Uuid::new_v4(),
        element_code: "C1".into(),
        element_libelle: "Lire".into(),
        composante: Some("fra".into()),
        date: NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(),
        statut: "positionne".into(),
        niveau_code: Some("satisfaisante".into()),
        niveau_libelle: Some("Maîtrise satisfaisante".into()),
        echelle_code: Some("maitrise".into()),
        motif_non_evaluable: None,
        source: "observation".into(),
        version: 2,
        auteur_user_id: Some(Uuid::new_v4()),
        publie: false,
        annule_le: Some(Utc::now()),
        element_retire: true,
    };
    relu::<_, t::PositionnementDto>(&p);
    let v = VersionPositionnement {
        version: 1,
        statut: "non_evalue".into(),
        niveau_code: None,
        auteur_user_id: Uuid::new_v4(),
        saisi_le: Utc::now(),
        remplace_le: Utc::now(),
    };
    relu::<_, t::VersionPositionnementDto>(&v);
    let prop = Proposition {
        rang: Some(3),
        niveau_code: Some("satisfaisante".into()),
        nb_elements: 3,
        nb_positionnements: 5,
        methode: "plus_recent".into(),
        explication: "…".into(),
    };
    relu::<_, t::PropositionSyntheseDto>(&prop);
    let vide = Proposition {
        rang: None,
        niveau_code: None,
        nb_elements: 1,
        nb_positionnements: 1,
        methode: "meilleur".into(),
        explication: "…".into(),
    };
    relu::<_, t::PropositionSyntheseDto>(&vide);
    let s = SyntheseVue {
        id: Uuid::new_v4(),
        eleve_id: Uuid::new_v4(),
        matiere_id: Uuid::new_v4(),
        periode_id: Uuid::new_v4(),
        statut: "valide".into(),
        niveau_code: Some("fragile".into()),
        proposition_rang: Some(3),
        different_de_la_proposition: true,
        version: 2,
        auteur_user_id: Uuid::new_v4(),
        modifie_le: Utc::now(),
    };
    relu::<_, t::SyntheseDto>(&s);
}

/// Les commandes écrites par le web se relisent dans celles du serveur.
#[test]
fn commandes_du_web_relues_par_le_serveur() {
    let c = t::PositionnerDto {
        eleve_id: Uuid::new_v4(),
        element_id: Uuid::new_v4(),
        date: Some(NaiveDate::from_ymd_opt(2026, 12, 3).unwrap()),
        statut: "positionne".into(),
        niveau: Some("fragile".into()),
        motif: None,
    };
    let s: Positionner = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
    assert_eq!(
        (s.statut.as_str(), s.niveau.as_deref(), s.date),
        ("positionne", Some("fragile"), c.date)
    );
    let sans_date = t::PositionnerDto {
        date: None,
        niveau: None,
        statut: "non_evalue".into(),
        ..c
    };
    let s: Positionner = serde_json::from_value(serde_json::to_value(&sans_date).unwrap()).unwrap();
    assert_eq!((s.date, s.niveau), (None, None));
    let v = t::ValiderSyntheseDto {
        eleve_id: Uuid::new_v4(),
        matiere_id: Uuid::new_v4(),
        periode_id: Uuid::new_v4(),
        statut: "valide".into(),
        niveau: Some("fragile".into()),
    };
    let s: ValiderSynthese = serde_json::from_value(serde_json::to_value(&v).unwrap()).unwrap();
    assert_eq!(
        (s.statut.as_str(), s.niveau.as_deref()),
        ("valide", Some("fragile"))
    );
}
