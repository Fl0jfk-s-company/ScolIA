//! Pilotage des stages (socle 39, lot ST11) : rôle refusé, tableau, export protégé des formules, relance d'un
//! organisme, journal de recherche.

use super::*;
use crate::ref_commun::Acteur;
use crate::tests_stages_st1b::*;
use ent_types::stages_pilotage::*;

#[tokio::test]
async fn st11_tableau_export_et_role_refuse() {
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
    let filtre = FiltrePilotageStages {
        periode_id: Some(dec.periode),
        classe: None,
    };
    let s = ent
        .creer_dossier_stage_for_actor(
            etab,
            adm.user_id,
            "administratif",
            corps_creation(&cast, &dec),
        )
        .await
        .unwrap();

    assert!(matches!(
        ent.pilotage_stages_for_actor(&prof, &filtre).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.export_pilotage_stages_for_actor(&prof, &filtre).await,
        Err(EntDbError::Forbidden)
    ));

    // En recherche : l'élève est attendu et figure sans stage.
    let t = ent.pilotage_stages_for_actor(&adm, &filtre).await.unwrap();
    assert_eq!(t.lignes.iter().map(|l| l.attendus).sum::<u32>(), 1);
    assert_eq!(t.lignes.iter().map(|l| l.trouves).sum::<u32>(), 0);
    assert!(t.sans_stage.iter().any(|e| e.eleve_id == cast.eleve_lea_id));

    ent.modifier_dossier_stage_for_actor(
        etab,
        adm.user_id,
        "administratif",
        s.id,
        corps_fiche(1, &dec),
    )
    .await
    .unwrap();
    let t = ent.pilotage_stages_for_actor(&adm, &filtre).await.unwrap();
    assert_eq!(t.lignes.iter().map(|l| l.trouves).sum::<u32>(), 1);
    assert_eq!(t.lignes.iter().map(|l| l.signes).sum::<u32>(), 0);
    assert!(t.sans_stage.is_empty());

    // Convention signée ailleurs puis importée : le stage est signé sans ligne `ent_stage_convention`.
    sqlx::query("UPDATE ent_stage SET etat = 'signe' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(s.id)
        .execute(&pool)
        .await
        .unwrap();
    let t = ent.pilotage_stages_for_actor(&adm, &filtre).await.unwrap();
    assert_eq!(t.lignes.iter().map(|l| l.signes).sum::<u32>(), 1);

    // Un nom d'organisme qui commence par « = » ne devient pas une formule.
    sqlx::query(
        "UPDATE ent_entreprise SET raison_sociale = '=1+1' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(dec.organisme)
    .execute(&pool)
    .await
    .unwrap();
    let csv = String::from_utf8(
        ent.export_pilotage_stages_for_actor(&adm, &filtre)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(csv.contains(";'=1+1;"), "{csv}");
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_stage_export WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn st11_relance_organisme_et_journal_de_recherche() {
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
    let parent = Acteur {
        etablissement_id: etab,
        user_id: cast.parent_lea.user_id,
        role: "parent",
    };
    let autre = Acteur {
        etablissement_id: etab,
        user_id: cast.parent_tom.user_id,
        role: "parent",
    };
    let dec = decor(&ent, &cast, &pool, true).await;
    let relance = SolliciterBody {
        contact_id: dec.tuteur,
        message: None,
    };
    assert!(matches!(
        ent.solliciter_organisme_stage_for_actor(&prof, dec.organisme, relance.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.solliciter_organisme_stage_for_actor(&adm, dec.organisme, relance.clone())
        .await
        .unwrap();
    // Pas deux fois de suite sans réponse.
    assert!(ent
        .solliciter_organisme_stage_for_actor(&adm, dec.organisme, relance)
        .await
        .is_err());
    let l = ent
        .sollicitations_stage_for_actor(&adm, dec.organisme)
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    ent.repondre_sollicitation_stage_for_actor(
        &adm,
        l[0].id,
        ReponseSollicitationBody {
            reponse: "oui".into(),
            places: Some(2),
            note: None,
        },
    )
    .await
    .unwrap();
    let l = ent
        .sollicitations_stage_for_actor(&adm, dec.organisme)
        .await
        .unwrap();
    assert_eq!(
        (l[0].reponse.as_deref(), l[0].places),
        (Some("oui"), Some(2))
    );

    let demarche = NoterDemarcheBody {
        entreprise: "Boulangerie du coin".into(),
        contactee_le: d(2020, 1, 15),
        moyen: "visite".into(),
        resultat: "en_attente".into(),
        note: None,
    };
    for tiers in [&prof, &autre] {
        assert!(matches!(
            ent.noter_demarche_stage_for_actor(tiers, cast.eleve_lea_id, demarche.clone())
                .await,
            Err(EntDbError::Forbidden)
        ));
    }
    let id = ent
        .noter_demarche_stage_for_actor(&parent, cast.eleve_lea_id, demarche)
        .await
        .unwrap();
    ent.resultat_demarche_stage_for_actor(
        &parent,
        cast.eleve_lea_id,
        id,
        ResultatDemarcheBody {
            resultat: "refusee".into(),
        },
    )
    .await
    .unwrap();
    let j = ent
        .journal_recherche_stage_for_actor(&adm, cast.eleve_lea_id)
        .await
        .unwrap();
    assert_eq!(j.demarches.len(), 1);
    assert_eq!(
        (
            j.demarches[0].auteur.as_str(),
            j.demarches[0].resultat.as_str()
        ),
        ("responsable", "refusee")
    );
    let mes = ent
        .mes_eleves_recherche_stage_for_actor(&parent)
        .await
        .unwrap();
    assert!(mes.iter().any(|e| e.eleve_id == cast.eleve_lea_id));
    assert!(ent
        .journal_recherche_stage_for_actor(&autre, cast.eleve_lea_id)
        .await
        .is_err());
}
