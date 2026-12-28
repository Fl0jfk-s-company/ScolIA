//! Mobilité internationale (socle 39, lot ST9) : rôle refusé, organisme étranger, pièces exigées, départ bloqué,
//! contacts d'urgence, retrait.

use super::*;
use crate::ref_commun::Acteur;
use crate::tests_stages_st1b::*;
use ent_types::stages_mobilite::*;
use uuid::Uuid;

fn piece(etat: &str, fin: Option<chrono::NaiveDate>, motif: Option<&str>) -> PieceMobiliteBody {
    PieceMobiliteBody {
        etat: etat.into(),
        reference: Some("DOC-1".into()),
        valide_jusqu_au: fin,
        motif: motif.map(str::to_string),
    }
}

#[tokio::test]
async fn st9_pieces_exigees_depart_bloque_et_contacts() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = Acteur {
        etablissement_id: etab,
        user_id: cast.administratif.user_id,
        role: "administratif",
    };
    let prof = Acteur {
        etablissement_id: etab,
        user_id: cast.prof.user_id,
        role: "prof",
    };
    let dec = decor(&ent, &cast, &pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(
            etab,
            adm.user_id,
            "administratif",
            corps_creation(&cast, &dec),
        )
        .await
        .unwrap();
    let s = ent
        .modifier_dossier_stage_for_actor(
            etab,
            adm.user_id,
            "administratif",
            s.id,
            corps_fiche(1, &dec),
        )
        .await
        .unwrap();
    let stage = s.id;
    let declarer = DeclarerMobiliteBody {
        pays: "de".into(),
        convention_langue: Some("de".into()),
    };

    // Le professeur, qui n'est rien pour ce dossier, ne déclare rien et ne lit rien.
    assert!(matches!(
        ent.declarer_mobilite_stage_for_actor(&prof, stage, declarer.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.mobilite_stage_for_actor(&prof, stage).await,
        Err(EntDbError::Forbidden)
    ));

    // La France n'est pas une mobilité.
    assert!(ent
        .declarer_mobilite_stage_for_actor(
            &adm,
            stage,
            DeclarerMobiliteBody {
                pays: "FR".into(),
                convention_langue: None
            },
        )
        .await
        .is_err());
    ent.declarer_mobilite_stage_for_actor(&adm, stage, declarer)
        .await
        .unwrap();
    let m = ent.mobilite_stage_for_actor(&adm, stage).await.unwrap();
    assert!(m.declaree && !m.depart_possible);
    // Élève de 14 ans : l'autorisation de sortie du territoire est exigée.
    for code in [
        "ast",
        "assurance_rapatriement",
        "assurance_rc",
        "ariane",
        "convention_bilingue",
        "contact_urgence",
    ] {
        assert!(
            m.manquants.iter().any(|x| x == code),
            "{code} : {:?}",
            m.manquants
        );
    }

    // Une assurance vérifiée sans échéance est refusée ; « sans objet » ne vaut que pour Ariane.
    assert!(ent
        .piece_mobilite_stage_for_actor(&adm, stage, "assurance_rc", piece("verifiee", None, None))
        .await
        .is_err());
    assert!(ent
        .piece_mobilite_stage_for_actor(&adm, stage, "ast", piece("sans_objet", None, Some("non")))
        .await
        .is_err());
    // Une assurance qui expire avant la fin du stage ne compte pas.
    ent.piece_mobilite_stage_for_actor(
        &adm,
        stage,
        "assurance_rc",
        piece("verifiee", Some(d(2098, 12, 9)), None),
    )
    .await
    .unwrap();
    let m = ent.mobilite_stage_for_actor(&adm, stage).await.unwrap();
    assert!(m.manquants.iter().any(|x| x == "assurance_rc"));
    for code in [
        "ast",
        "assurance_rapatriement",
        "assurance_rc",
        "convention_bilingue",
    ] {
        ent.piece_mobilite_stage_for_actor(
            &adm,
            stage,
            code,
            piece("verifiee", Some(d(2099, 1, 31)), None),
        )
        .await
        .unwrap();
    }
    ent.piece_mobilite_stage_for_actor(
        &adm,
        stage,
        "ariane",
        piece("sans_objet", None, Some("Nationalité étrangère")),
    )
    .await
    .unwrap();
    let m = ent.mobilite_stage_for_actor(&adm, stage).await.unwrap();
    assert_eq!(m.manquants, ["contact_urgence"]);
    ent.contacts_urgence_stage_for_actor(
        &adm,
        stage,
        ContactsUrgenceBody {
            contacts: vec![ContactUrgenceDto {
                nom: "Mme Martin".into(),
                lien: "mère".into(),
                telephone: "+33 6 00 00 00 00".into(),
                email: None,
            }],
        },
    )
    .await
    .unwrap();
    let m = ent.mobilite_stage_for_actor(&adm, stage).await.unwrap();
    assert!(m.depart_possible && m.contacts.len() == 1);

    // Sans convention signée, le départ reste refusé.
    assert!(ent
        .depart_mobilite_stage_for_actor(&adm, stage)
        .await
        .is_err());

    ent.retirer_mobilite_stage_for_actor(
        &adm,
        stage,
        RetirerMobiliteBody {
            motif: "Erreur de saisie".into(),
        },
    )
    .await
    .unwrap();
    assert!(
        !ent.mobilite_stage_for_actor(&adm, stage)
            .await
            .unwrap()
            .declaree
    );
}

#[tokio::test]
async fn st9_organisme_etranger_sans_siret() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = Acteur {
        etablissement_id: etab,
        user_id: cast.administratif.user_id,
        role: "administratif",
    };
    let prof = Acteur {
        etablissement_id: etab,
        user_id: cast.prof.user_id,
        role: "prof",
    };
    let dec = decor(&ent, &cast, &pool, true).await;
    let (version,): (i32,) = sqlx::query_as(
        "SELECT version FROM ent_entreprise WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(dec.organisme)
    .fetch_one(&pool)
    .await
    .unwrap();
    let corps = OrganismeEtrangerBody {
        version,
        pays: "BE".into(),
        identifiant_type: "Numéro d'entreprise (BCE)".into(),
        identifiant: "0123.456.789".into(),
    };
    assert!(matches!(
        ent.organisme_etranger_stage_for_actor(&prof, dec.organisme, corps.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.organisme_etranger_stage_for_actor(&adm, dec.organisme, corps.clone())
        .await
        .unwrap();
    let (pays, type_o, identifiant): (String, String, Option<String>) = sqlx::query_as(
        "SELECT pays, type, identifiant_national FROM ent_entreprise WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(dec.organisme)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (pays.as_str(), type_o.as_str(), identifiant.as_deref()),
        ("BE", "etranger", Some("0123.456.789"))
    );
    // La version a avancé : la même saisie est refusée.
    assert!(ent
        .organisme_etranger_stage_for_actor(&adm, dec.organisme, corps)
        .await
        .is_err());
    assert!(ent
        .organisme_etranger_stage_for_actor(
            &adm,
            Uuid::new_v4(),
            OrganismeEtrangerBody {
                version: 1,
                pays: "BE".into(),
                identifiant_type: "x".into(),
                identifiant: "y".into(),
            },
        )
        .await
        .is_err());
}
