//! Socle 36, compléments (billet de sortie neutre, service social). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::{activer_n1, agent, labo};
use crate::tests_suivi_so4::eleve_compte;
use chrono::{Duration, Utc};

async fn situations(ent: &PgEnt, etab: uuid::Uuid, rdv: uuid::Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT etat FROM ent_asd_situation WHERE etablissement_id = $1 AND origine_ref_type = 'socle_suivi_sortie' AND origine_ref_id = $2",
    )
    .bind(etab)
    .bind(rdv)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

/// SOC-155 : le billet n'existe qu'après confirmation, une seule fois, et tombe avec le rendez-vous annulé.
#[tokio::test]
async fn billet_de_sortie_apres_confirmation_une_seule_fois_et_annule_avec_le_rendez_vous() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (eleve, psy) = (
        eleve_compte(&ent, etab, cast.eleve_lea_id).await,
        cast.psys[0].user_id,
    );
    donner(&ent, etab, psy, &["suivi.rdv.gerer"]).await;
    activer_n1(&ent, etab, psy).await;
    let debut = Utc::now() + Duration::days(2);
    let rdv = ent
        .rdv_proposer(
            etab,
            psy,
            "psy",
            cast.eleve_lea_id,
            None,
            debut,
            debut + Duration::minutes(30),
        )
        .await
        .unwrap();
    assert!(
        ent.rdv_billet_sortie(etab, psy, "psy", rdv).await.is_err(),
        "pas avant la confirmation"
    );
    ent.rdv_repondre_eleve(etab, eleve, "eleve", rdv, true)
        .await
        .unwrap();
    assert!(ent
        .rdv_billet_sortie(etab, cast.prof.user_id, "prof", rdv)
        .await
        .is_err());
    ent.rdv_billet_sortie(etab, psy, "psy", rdv).await.unwrap();
    ent.rdv_billet_sortie(etab, psy, "psy", rdv).await.unwrap();
    assert_eq!(situations(&ent, etab, rdv).await, ["active"]);
    ent.rdv_etat(etab, psy, "psy", rdv, "annule").await.unwrap();
    assert_eq!(situations(&ent, etab, rdv).await, ["annulee"]);
}

/// Le service social exige le niveau 1, le droit et l'appartenance au cercle social : le droit seul ne suffit pas.
#[tokio::test]
async fn le_service_social_exige_le_cercle_social() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let ass = cast.psys[0].user_id;
    donner(&ent, etab, ass, &["suivi.fonds_social.instruire"]).await;
    activer_n1(&ent, etab, ass).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap() - Duration::days(1);
    assert!(ent
        .social_entretien_saisir(etab, ass, "psy", cast.eleve_lea_id, jour, 30, "inconnue")
        .await
        .is_err());
    let nature = crate::suivi_social_compl::NATURES_ENTRETIEN[0];
    assert!(
        ent.social_entretien_saisir(etab, ass, "psy", cast.eleve_lea_id, jour, 30, nature)
            .await
            .is_err(),
        "hors cercle social"
    );
    sqlx::query(
        "INSERT INTO ent_sui_cercle_membre (id, etablissement_id, cercle, agent_id, role_cercle, du, ajoute_par_user_id) \
         VALUES (gen_random_uuid(),$1,'social',$2,'membre',ent_aujourdhui_etab($1),$3)",
    )
    .bind(etab)
    .bind(agent(&ent, etab, ass).await)
    .bind(ass)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.social_entretien_saisir(etab, ass, "psy", cast.eleve_lea_id, jour, 30, nature)
        .await
        .unwrap();
    assert_eq!(
        ent.social_suivi(etab, ass, "psy")
            .await
            .unwrap()
            .entretiens
            .len(),
        1
    );
    let dossier = ent
        .social_accompagnement_ouvrir(etab, ass, "psy", cast.eleve_lea_id)
        .await
        .unwrap();
    ent.social_demarche_noter(
        etab,
        ass,
        "psy",
        dossier,
        crate::suivi_social_compl::DEMARCHES[0],
    )
    .await
    .unwrap();
    assert!(ent
        .social_demarche_noter(etab, ass, "psy", dossier, "n_importe_quoi")
        .await
        .is_err());
}

/// SOC-245, SOC-309, SOC-310 : la mesure connue ne se clôt pas par un proche ; le périmètre d'une fuite la compte et ne nomme
/// jamais l'enfant de celui qui le demande.
#[tokio::test]
async fn mesure_connue_et_perimetre_de_fuite() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (cpe, dir, lea) = (cast.cpe.user_id, cast.direction.user_id, cast.eleve_lea_id);
    crate::tests_suivi_so2::preparer(&ent, &cast).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let mesure = ent
        .mesure_connue_saisir(
            etab,
            cpe,
            "cpe",
            &crate::suivi_compl::MesureSaisie {
                eleve_id: lea,
                type_code: "mesure_educative".into(),
                contact_nom: "Service éducatif".into(),
                contact_telephone: Some("0102030405".into()),
                contact_courriel: None,
                depuis: jour,
            },
        )
        .await
        .unwrap();
    let fuite = |acteur| ent.fuite_perimetre(etab, acteur, "direction", cpe, jour, jour);
    assert!(
        fuite(dir).await.unwrap().eleves.contains(&lea),
        "la mesure saisie compte dans le périmètre"
    );
    // La direction devient responsable de l'élève : ni périmètre nominatif, ni clôture.
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, lien) VALUES (gen_random_uuid(), $1, $2, $3, 'mere')")
        .bind(etab)
        .bind(lea)
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(!fuite(dir).await.unwrap().eleves.contains(&lea));
    assert!(ent
        .mesure_connue_clore(etab, dir, "direction", mesure)
        .await
        .is_err());
    ent.mesure_connue_clore(etab, cpe, "cpe", mesure)
        .await
        .unwrap();
    assert!(ent
        .mesures_connues(etab, cpe, "cpe")
        .await
        .unwrap()
        .is_empty());
}

/// SOC-183 : une note héritée se détruit au dossier, à son instantané et à l'entretien ; il en reste un procès-verbal.
#[tokio::test]
async fn note_heritee_detruite_partout() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (psy, lea) = (cast.psys[0].user_id, cast.eleve_lea_id);
    donner(&ent, etab, psy, &["suivi.psy.saisir"]).await;
    activer_n1(&ent, etab, psy).await;
    sqlx::query(
        "INSERT INTO ent_sui_cercle_membre (id, etablissement_id, cercle, agent_id, role_cercle, du, ajoute_par_user_id) \
         VALUES (gen_random_uuid(),$1,'psy',$2,'membre',ent_aujourdhui_etab($1),$3)",
    )
    .bind(etab)
    .bind(agent(&ent, etab, psy).await)
    .bind(psy)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Contenu d'avant le gel : posé sans les déclencheurs, comme une reprise.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "DELETE FROM ent_psy_dossier_instantane WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(lea)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query("DELETE FROM ent_psy_dossier WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(lea)
        .execute(&mut *tx)
        .await
        .unwrap();
    let dossier: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO ent_psy_dossier (id, etablissement_id, eleve_id, note_confidentielle, updated_by_user_id) \
         VALUES (gen_random_uuid(), $1, $2, 'Note ancienne', $3) RETURNING id",
    )
    .bind(etab).bind(lea).bind(psy).fetch_one(&mut *tx).await.unwrap();
    let entretien: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO ent_psy_entretien (id, etablissement_id, eleve_id, jour, kind, duree_minutes, note_confidentielle, created_by_user_id) \
         VALUES (gen_random_uuid(), $1, $2, ent_aujourdhui_etab($1), 'individuel', 30, 'Autre note', $3) RETURNING id",
    )
    .bind(etab).bind(lea).bind(psy).fetch_one(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    assert!(ent
        .heritage_decider(etab, cast.cpe.user_id, "cpe", "dossier", dossier, true)
        .await
        .is_err());
    ent.heritage_decider(etab, psy, "psy", "dossier", dossier, true)
        .await
        .unwrap();
    ent.heritage_decider(etab, psy, "psy", "entretien", entretien, true)
        .await
        .unwrap();
    let restes: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM ent_psy_dossier WHERE id = $1 AND note_confidentielle <> '') \
              + (SELECT count(*) FROM ent_psy_dossier_instantane WHERE dossier_id = $1 AND note_confidentielle <> '') \
              + (SELECT count(*) FROM ent_psy_entretien WHERE id = $2 AND note_confidentielle <> '')",
    )
    .bind(dossier).bind(entretien).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(restes, 0);
    let pv: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sui_heritage_decision WHERE source_id IN ($1, $2) AND decision = 'detruite'")
        .bind(dossier).bind(entretien).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(pv, 2);
}
