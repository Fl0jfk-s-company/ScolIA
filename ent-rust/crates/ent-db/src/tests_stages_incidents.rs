//! Incidents d'un stage (socle 39, lot ST3) : arrêts, rupture, jour au lycée, accident, et ce que l'appel attend.

use super::*;
use crate::ref_commun::Acteur;
use crate::tests_stages_st1b::*;
use ent_types::stages_incidents::*;
use uuid::Uuid;

#[tokio::test]
async fn arrets_rupture_accident_et_appel() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let adm = Acteur {
        etablissement_id: etab,
        user_id: cast.administratif.user_id,
        role: "administratif",
    };
    let dir = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: "direction",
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
    sqlx::query("UPDATE ent_stage SET etat = 'signe' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(stage)
        .execute(&pool)
        .await
        .unwrap();
    // Convention signée posée directement : la signature complète a son propre essai.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_stage_convention (id, etablissement_id, stage_id, document_id, circuit_id, etat, signee_le)
         VALUES ($3, $1, $2, $3, $3, 'signee', now())",
    )
    .bind(etab)
    .bind(stage)
    .bind(Uuid::new_v4())
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    // L'appel attend-il l'élève « en stage » ce jour-là ?
    let en_stage = |jour: chrono::NaiveDate| {
        let pool = pool.clone();
        let eleve = cast.eleve_lea_id;
        async move {
            let mut tx = crate::tenant_tx::TenantTx::begin(&pool, etab)
                .await
                .unwrap();
            crate::assiduite_attendus::synchroniser(&mut tx, etab, jour, &[eleve])
                .await
                .unwrap();
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_asd_situation WHERE etablissement_id = $1 AND eleve_id = $2
                    AND origine_ref_type = 'socle_stage' AND debut_jour = $3 AND etat = 'active'",
            )
            .bind(etab)
            .bind(eleve)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            tx.commit().await.unwrap();
            n == 1
        }
    };
    let (du, au) = (s.du.unwrap(), s.au.unwrap());
    let jour = du + chrono::Duration::days(1);
    assert!(en_stage(jour).await);

    // ST7 : une séance de la classe de la période est comptée comme touchée, et l'élève ne l'a pas à son
    // emploi du temps.
    let (annee, classe): (Uuid, Uuid) = sqlx::query_as(
        "SELECT c.annee_id, c.id FROM ent_stage_periode_public pb
           JOIN ent_classe c ON c.id = pb.classe_id WHERE pb.periode_id = $1 LIMIT 1",
    )
    .bind(dec.periode)
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_edt_seance (id, etablissement_id, annee_id, creneau_id, jour, classe_id, classe, prof_user_id,
                matiere_libelle, heure_debut, heure_fin, etat, statut, origine)
         VALUES (gen_random_uuid(),$1,$2,gen_random_uuid(),$3,$4,'3A',$5,'Mathématiques','09:00','10:30','prevue','prevue','plan')",
    )
    .bind(etab)
    .bind(annee)
    .bind(jour)
    .bind(classe)
    .bind(cast.prof.user_id)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let filtre = ent_types::stages_pilotage::FiltreImpactEdtStages {
        periode_id: dec.periode,
        du: None,
        au: None,
    };
    let impact = ent
        .impact_edt_stages_for_actor(&adm, &filtre)
        .await
        .unwrap();
    assert_eq!(impact.classes.len(), 1);
    assert_eq!(
        (impact.classes[0].seances, impact.classes[0].minutes),
        (1, 90)
    );
    assert_eq!(impact.intervenants.len(), 1);
    assert!(matches!(
        ent.impact_edt_stages_for_actor(&prof, &filtre).await,
        Err(EntDbError::Forbidden)
    ));
    let semaine = ent
        .edt_semaine(
            &dir,
            crate::edt_admin::CibleEdt::Eleve(cast.eleve_lea_id),
            jour,
        )
        .await
        .unwrap();
    assert!(semaine.jours_stage.contains(&jour));
    assert!(semaine.seances.iter().all(|x| x.jour != jour));
    assert!(ent
        .list_edt_eleve_jour_for_actor(etab, "direction", dir.user_id, cast.eleve_lea_id, jour)
        .await
        .unwrap()
        .is_empty());

    // Jour au lycée : le professeur sans lien avec le dossier ne peut rien.
    assert!(matches!(
        ent.jour_au_lycee_stage_for_actor(&prof, stage, JourStageBody { jour })
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.jour_au_lycee_stage_for_actor(&adm, stage, JourStageBody { jour })
        .await
        .unwrap();
    assert!(!en_stage(jour).await);
    assert!(en_stage(du).await);

    // Interruption puis reprise.
    let corps = |m: &str, d: Option<chrono::NaiveDate>| ArretStageBody {
        motif_code: m.into(),
        date: d,
    };
    assert!(ent
        .arreter_stage_for_actor(&adm, stage, "interruption", corps("maladie_grave", None))
        .await
        .is_err());
    ent.arreter_stage_for_actor(
        &adm,
        stage,
        "interruption",
        corps("fermeture_organisme", Some(du)),
    )
    .await
    .unwrap();
    assert!(!en_stage(du).await);
    ent.reprendre_stage_for_actor(
        &adm,
        stage,
        JourStageBody {
            jour: du + chrono::Duration::days(2),
        },
    )
    .await
    .unwrap();
    assert!(!en_stage(du).await);
    assert!(en_stage(du + chrono::Duration::days(2)).await);

    // Accident : une échéance, un seul dossier par jour et par lieu.
    let acc = AccidentStageBody {
        survenu_le: du,
        connu_le: Some(du),
        lieu: "organisme".into(),
    };
    // Les dates du stage d'essai sont futures : l'accident ne peut pas encore avoir eu lieu.
    assert!(ent
        .ouvrir_accident_stage_for_actor(&adm, stage, acc)
        .await
        .is_err());

    // Rupture : la direction seule ; l'élève reste « en stage » jusqu'à la veille de l'effet.
    let effet = au - chrono::Duration::days(1);
    assert!(matches!(
        ent.arreter_stage_for_actor(&adm, stage, "rupture", corps("commun_accord", Some(effet)))
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.arreter_stage_for_actor(
        &dir,
        stage,
        "rupture",
        corps("violence_harcelement", Some(effet)),
    )
    .await
    .unwrap();
    assert!(!en_stage(effet).await);
    assert!(!en_stage(au).await);
    let vu = ent.incidents_stage_for_actor(&dir, stage).await.unwrap();
    assert_eq!(vu.etat, "rompu");
    assert!(!vu.peut_rompre && vu.arrets.iter().all(|a| a.motif_code.is_some()));
    let vu_adm = ent.incidents_stage_for_actor(&adm, stage).await.unwrap();
    assert!(vu_adm
        .arrets
        .iter()
        .any(|a| a.type_arret == "rupture" && a.motif_code.is_none()));
}
