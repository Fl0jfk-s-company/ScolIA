//! Suivi pendant le stage (socle 39) : lien du tuteur, signalements, évaluation validée portée au socle 22.

use super::*;
use crate::ref_commun::Acteur;
use crate::tests_stages_st1b::*;
use ent_types::stages::*;
use uuid::Uuid;

const BASE: &str = "http://labo.test";

/// Le dernier lien de suivi envoyé au tuteur.
fn jeton(ent: &PgEnt) -> Option<String> {
    ent.mailer()
        .dry_run_corps()
        .into_iter()
        .rev()
        .find_map(|(_, _, t)| {
            t.split("/web/suivi-stage/")
                .nth(1)
                .map(|x| x.chars().take(64).collect())
        })
}

fn signal(t: &str, jour: Option<chrono::NaiveDate>, motif: Option<&str>) -> SignalerStageBody {
    SignalerStageBody {
        type_signalement: t.into(),
        jour,
        heure: None,
        motif: motif.map(str::to_string),
    }
}

#[tokio::test]
async fn lien_tuteur_signalements_et_evaluation_de_pfmp() {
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
    // Tant que la convention n'est pas signée, aucun lien ne part.
    assert!(ent
        .envoyer_lien_tuteur_for_actor(&adm, stage, BASE)
        .await
        .is_err());
    sqlx::query("UPDATE ent_stage SET etat = 'signe' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(stage)
        .execute(&pool)
        .await
        .unwrap();

    // STG-232 : un message aux tuteurs de la période ; le même ne repart pas aussitôt, une autre personne ne l'envoie pas.
    let periode: Uuid = sqlx::query_scalar(
        "SELECT periode_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_one(&pool)
    .await
    .unwrap();
    let dir = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: "direction",
    };
    let r = ent
        .stages_message_tuteurs_for_actor(&dir, periode, "Accueil du 12", "Merci de votre accueil.")
        .await
        .unwrap();
    assert_eq!((r.envoyes, r.non_envoyes), (1, 0));
    assert!(ent
        .mailer()
        .dry_run_corps()
        .iter()
        .any(|(_, _, t)| t.contains("Merci de votre accueil.")));
    assert!(ent
        .stages_message_tuteurs_for_actor(&dir, periode, "Accueil du 12", "Merci de votre accueil.")
        .await
        .is_err());
    assert!(ent
        .stages_message_tuteurs_for_actor(&parent, periode, "Accueil", "Bonjour")
        .await
        .is_err());

    // Le professeur n'est rien pour ce dossier tant qu'il n'en est pas le référent.
    assert!(matches!(
        ent.suivi_stage_for_actor(&prof, stage).await,
        Err(EntDbError::Forbidden)
    ));
    let personne: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(prof.user_id)
            .fetch_optional(&pool)
            .await
            .unwrap();
    let referent = match personne {
        Some((p,)) => p,
        None => {
            sqlx::query(
                "UPDATE ent_personne SET user_id = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(dec.referent)
            .bind(prof.user_id)
            .execute(&pool)
            .await
            .unwrap();
            dec.referent
        }
    };
    sqlx::query(
        "UPDATE ent_stage SET referent_personne_id = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(stage)
    .bind(referent)
    .execute(&pool)
    .await
    .unwrap();
    let suivi = ent.suivi_stage_for_actor(&prof, stage).await.unwrap();
    assert!(suivi.peut_suivre && suivi.peut_valider && suivi.lien_envoye_le.is_none());

    ent.envoyer_lien_tuteur_for_actor(&prof, stage, BASE)
        .await
        .unwrap();
    let j = jeton(&ent).expect("lien du tuteur");
    let page = ent.lien_tuteur_lire(etab, &j).await.unwrap();
    assert!(page.evaluation.is_none() && page.mes_signalements.is_empty());
    assert!(ent.lien_tuteur_lire(etab, &"a".repeat(64)).await.is_err());

    // Signalements du tuteur : dates du stage, motif d'un incident, « tout va bien » une fois par jour.
    let jour = Some(d(2098, 12, 9));
    assert!(ent
        .lien_tuteur_signaler(etab, &j, signal("absence", Some(d(2098, 11, 1)), None))
        .await
        .is_err());
    assert!(ent
        .lien_tuteur_signaler(etab, &j, signal("incident", jour, None))
        .await
        .is_err());
    assert!(ent
        .lien_tuteur_signaler(etab, &j, signal("protege", jour, Some("x")))
        .await
        .is_err());
    ent.lien_tuteur_signaler(etab, &j, signal("absence", jour, None))
        .await
        .unwrap();
    // « Tout va bien » ne se dit pas d'un jour à venir.
    assert!(ent
        .lien_tuteur_signaler(etab, &j, signal("presence_ok", jour, None))
        .await
        .is_err());
    let aujourdhui = domain_eleve::horloge::jour_paris();
    sqlx::query("UPDATE ent_stage SET du = $3, au = $4 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(stage)
        .bind(aujourdhui - chrono::Duration::days(2))
        .bind(aujourdhui + chrono::Duration::days(10))
        .execute(&pool)
        .await
        .unwrap();
    for _ in 0..2 {
        ent.lien_tuteur_signaler(etab, &j, signal("presence_ok", None, None))
            .await
            .unwrap();
    }
    let page = ent.lien_tuteur_lire(etab, &j).await.unwrap();
    assert_eq!(page.mes_signalements.len(), 2);
    // La note de l'établissement ne sort pas chez le tuteur, seulement le fait que c'est traité.
    let absence = page
        .mes_signalements
        .iter()
        .find(|x| x.type_signalement == "absence")
        .unwrap()
        .id;
    let note = TraiterSignalementStageBody {
        note: "Famille appelée, situation fragile".into(),
    };
    ent.traiter_signalement_stage_for_actor(&prof, stage, absence, note)
        .await
        .unwrap();
    let page = ent.lien_tuteur_lire(etab, &j).await.unwrap();
    assert!(page
        .mes_signalements
        .iter()
        .all(|x| x.etat == "traite" && x.traite_note.is_none()));
    assert!(ent
        .suivi_stage_for_actor(&prof, stage)
        .await
        .unwrap()
        .signalements
        .iter()
        .any(|x| x.traite_note.is_some()));

    // La famille demande de l'aide ; le signalement protégé est réservé à l'élève.
    ent.alerter_mon_stage_for_actor(
        &parent,
        stage,
        signal("aide", None, Some("Horaires non tenus")),
    )
    .await
    .unwrap();
    // Le texte d'une demande d'aide reste au référent et à la direction.
    for (acteur, lisible) in [(&adm, false), (&prof, true)] {
        let vu = ent.suivi_stage_for_actor(acteur, stage).await.unwrap();
        let aide = vu
            .signalements
            .iter()
            .find(|x| x.type_signalement == "aide")
            .unwrap();
        assert_eq!(aide.motif.is_some(), lisible);
    }
    assert!(matches!(
        ent.alerter_mon_stage_for_actor(&parent, stage, signal("protege", None, Some("x")))
            .await,
        Err(EntDbError::Forbidden)
    ));
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND (eleve_id = $2 OR user_id = $3)")
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .bind(cast.cpe.user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)",
    )
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(cast.cpe.user_id)
    .execute(&pool)
    .await
    .unwrap();
    let eleve = Acteur {
        etablissement_id: etab,
        user_id: cast.cpe.user_id,
        role: "eleve",
    };
    ent.alerter_mon_stage_for_actor(
        &eleve,
        stage,
        signal("protege", None, Some("Propos déplacés")),
    )
    .await
    .unwrap();
    // Le référent et la direction sont prévenus, sans nom ni détail dans l'objet.
    let direction: (String,) = sqlx::query_as("SELECT email FROM ent_user WHERE id = $1")
        .bind(cast.direction.user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let alertes: Vec<_> = ent
        .mailer()
        .dry_run_corps()
        .into_iter()
        .filter(|(_, objet, _)| objet == "Un signalement vous attend dans l'ENT")
        .collect();
    assert!(alertes.iter().any(|(a, _, _)| *a == direction.0));
    assert!(alertes.len() >= 2 && alertes.iter().all(|(_, _, t)| !t.contains("Propos")));
    // Le référent le lit ; le secrétariat ne le voit pas, même dans le compte.
    let vu = ent.suivi_stage_for_actor(&prof, stage).await.unwrap();
    assert!(vu
        .signalements
        .iter()
        .any(|x| x.type_signalement == "protege"));
    let vu_adm = ent.suivi_stage_for_actor(&adm, stage).await.unwrap();
    assert!(vu_adm
        .signalements
        .iter()
        .all(|x| x.type_signalement != "protege"));
    assert!(!vu_adm.peut_valider);
    let compte = |l: Vec<StageSuiviDto>| {
        l.into_iter()
            .find(|x| x.stage_id == stage)
            .map(|x| x.a_traiter)
    };
    assert_eq!(
        compte(ent.stages_suivis_for_actor(&prof).await.unwrap()),
        Some(2)
    );
    assert_eq!(
        compte(ent.stages_suivis_for_actor(&adm).await.unwrap()),
        Some(1)
    );
    let protege = vu
        .signalements
        .iter()
        .find(|x| x.type_signalement == "protege")
        .unwrap()
        .id;
    let note = |n: &str| TraiterSignalementStageBody { note: n.into() };
    assert!(ent
        .traiter_signalement_stage_for_actor(&adm, stage, protege, note("vu"))
        .await
        .is_err());
    ent.traiter_signalement_stage_for_actor(&prof, stage, protege, note("Entretien fait"))
        .await
        .unwrap();
    // Le signalement protégé a mis le stage à l'abri (R-SG28) : la direction lève avant la suite.
    let direction = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: "direction",
    };
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_err());
    ent.lever_abri_stage_for_actor(
        &direction,
        stage,
        ent_types::stages_abri::LeverAbriBody {
            motif: "Entretien fait, signalement non fondé".into(),
        },
    )
    .await
    .unwrap();

    // Évaluation : le référent choisit, le tuteur propose, le référent valide.
    let (e1, e2) =
        crate::tests_competences_c2::referentiel(&ent, etab, cast.direction.user_id).await;
    let refs = ent.competences_stage_for_actor(&prof, stage).await.unwrap();
    assert!(refs.iter().any(|r| r.elements.iter().any(|e| e.id == e1)));
    ent.demander_evaluation_stage_for_actor(
        &prof,
        stage,
        DemanderEvaluationStageBody {
            elements: vec![e1, e2],
        },
        BASE,
    )
    .await
    .unwrap();
    // Chaque envoi remplace le lien : l'ancien ne vaut plus.
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_err());
    let j = jeton(&ent).unwrap();
    let eval = ent
        .lien_tuteur_lire(etab, &j)
        .await
        .unwrap()
        .evaluation
        .expect("évaluation demandée");
    assert_eq!(eval.lignes.len(), 2);
    let niveau = eval.lignes[0].echelle[0].code.clone();
    let niveaux = vec![NiveauStageBody {
        element_id: e1,
        niveau: niveau.clone(),
    }];
    let avis = EvaluerStageBody {
        niveaux: niveaux.clone(),
        commentaire: Some("Sérieux".into()),
    };
    ent.lien_tuteur_evaluer(etab, &j, avis.clone())
        .await
        .unwrap();
    // Une proposition n'écrit aucun positionnement.
    let positionnes = || async {
        sqlx::query_as::<_, (i64,)>(
            "SELECT count(*) FROM cmp_positionnement WHERE etablissement_id = $1 AND eleve_id = $2 AND source = 'pfmp'",
        )
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .fetch_one(&pool)
        .await
        .unwrap()
        .0
    };
    let avant = positionnes().await;
    assert!(matches!(
        ent.valider_evaluation_stage_for_actor(&adm, stage, avis.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.valider_evaluation_stage_for_actor(&prof, stage, avis.clone())
        .await
        .unwrap();
    assert_eq!(positionnes().await, avant + 1);
    assert!(ent
        .valider_evaluation_stage_for_actor(&prof, stage, avis.clone())
        .await
        .is_err());
    assert!(ent.lien_tuteur_evaluer(etab, &j, avis).await.is_err());
    // Note certificative proposée aux professeurs : bornée, lue par eux, jamais saisie dans les notes d'office.
    let note = |n| crate::stages_note::PropositionNote { note: n };
    assert!(matches!(ent.stage_note_proposer_for_actor(&adm, stage, note(Some(12.0))).await, Err(EntDbError::Forbidden)));
    assert!(ent.stage_note_proposer_for_actor(&prof, stage, note(Some(21.0))).await.is_err());
    ent.stage_note_proposer_for_actor(&prof, stage, note(Some(14.5))).await.unwrap();
    assert_eq!(ent.stage_note_proposee_for_actor(&prof, stage).await.unwrap(), Some(14.5));
    ent.stage_notes_proposees_for_actor(&prof).await.unwrap();
    ent.stage_note_proposer_for_actor(&prof, stage, note(None)).await.unwrap();
    assert_eq!(ent.stage_note_proposee_for_actor(&prof, stage).await.unwrap(), None);

    // Le tuteur ne voit ni le bilan ni la décision du référent.
    let e = ent
        .lien_tuteur_lire(etab, &j)
        .await
        .unwrap()
        .evaluation
        .unwrap();
    assert!(e.bilan_referent.is_none() && e.lignes.iter().all(|l| l.niveau_valide.is_none()));

    // Contact désactivé : le lien ne vaut plus rien.
    let actif = |oui: bool| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE ent_entreprise_contact SET actif = $3, desactive_le = CASE WHEN $3 THEN NULL ELSE now() END WHERE etablissement_id = $1 AND id = (SELECT tuteur_contact_id FROM ent_stage WHERE id = $2)")
                .bind(etab)
                .bind(stage)
                .bind(oui)
                .execute(&pool)
                .await
                .unwrap();
        }
    };
    actif(false).await;
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_err());
    actif(true).await;
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_ok());

    // Convention rompue : le lien tombe, mais l'élève peut toujours parler.
    let etat = |e: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE ent_stage SET etat = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(stage)
                .bind(e)
                .execute(&pool)
                .await
                .unwrap();
        }
    };
    etat("rompu").await;
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_err());
    ent.alerter_mon_stage_for_actor(
        &eleve,
        stage,
        signal("protege", None, Some("Je peux en parler maintenant")),
    )
    .await
    .unwrap();
    assert_eq!(
        compte(ent.stages_suivis_for_actor(&prof).await.unwrap()),
        Some(2)
    );
    etat("signe").await;
    // Le second signalement protégé a remis le stage à l'abri : le lien reste fermé jusqu'à la levée.
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_err());
    ent.lever_abri_stage_for_actor(
        &direction,
        stage,
        ent_types::stages_abri::LeverAbriBody {
            motif: "Entretien fait avec l'élève et la famille".into(),
        },
    )
    .await
    .unwrap();
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_ok());

    // Un autre tuteur sur le dossier : le lien envoyé au précédent tombe.
    sqlx::query(
        "UPDATE ent_stage SET tuteur_contact_id = NULL WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(stage)
    .execute(&pool)
    .await
    .unwrap();
    assert!(ent.lien_tuteur_lire(etab, &j).await.is_err());

    // Le calendrier fait avancer un stage signé ; évaluation déjà validée, il finit « évalué ».
    sqlx::query("UPDATE ent_stage SET etat = 'signe', du = ent_aujourdhui_etab($1) - 10, au = ent_aujourdhui_etab($1) - 3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(stage)
        .execute(&pool)
        .await
        .unwrap();
    assert!(ent.avancer_etats_stages_tache().await.unwrap() >= 2);
    let (fin_etat,): (String,) = sqlx::query_as("SELECT etat FROM ent_stage WHERE id = $1")
        .bind(stage)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(fin_etat, "evalue");
}
