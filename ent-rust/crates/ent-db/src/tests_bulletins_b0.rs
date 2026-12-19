//! Socle 23, lot B0 : la décision du conseil garde ses valeurs remplacées (BD1), se verrouille une fois le conseil tenu, et
//! un vœu portant un avis du conseil ne se supprime pas (BD5). Contre la base locale de test (feature `labo`).

use crate::tests_evaluations::{labo, monde};
use domain_eleve::today_utc;
use ent_types::evaluations::*;
use uuid::Uuid;

fn decision(eleve: Uuid, mention: &str, texte: &str) -> DecisionConseilBody {
    DecisionConseilBody {
        eleve_id: eleve,
        appreciation: texte.into(),
        mention: Some(mention.into()),
        decision_code: Some("passage".into()),
        avis_orientation: None,
    }
}

#[tokio::test]
async fn la_decision_garde_l_ancienne_valeur_et_se_verrouille_au_conseil_tenu() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let m = monde(&ent, &cast).await;
    let (etab, dir, a) = (m.etab, cast.direction.user_id, m.eleves[0]);
    let conseil = ent
        .creer_conseil_eva_for_actor(etab, dir, "direction", &CreerConseilBody {
            classe_id: m.classe,
            periode_id: m.periode,
            jour: today_utc(),
            heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            lieu: "Salle 12".into(),
        })
        .await
        .unwrap();
    ent.decider_conseil_eva_for_actor(etab, dir, "direction", conseil.id, &decision(a, "encouragements", "Bon trimestre.")).await.unwrap();
    // Même valeur redéposée : rien à journaliser.
    ent.decider_conseil_eva_for_actor(etab, dir, "direction", conseil.id, &decision(a, "encouragements", "Bon trimestre.")).await.unwrap();
    ent.decider_conseil_eva_for_actor(etab, dir, "direction", conseil.id, &decision(a, "felicitations", "Très bon trimestre.")).await.unwrap();
    let journal: Vec<(Option<String>, String)> = sqlx::query_as(
        "SELECT mention, appreciation FROM ent_conseil_classe_dossier_journal WHERE etablissement_id = $1 AND conseil_id = $2 AND eleve_id = $3 ORDER BY remplace_le",
    )
    .bind(etab)
    .bind(conseil.id)
    .bind(a)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(journal, vec![(Some("encouragements".into()), "Bon trimestre.".into())], "l'ancienne valeur est au journal, une seule fois");
    assert!(sqlx::query("DELETE FROM ent_conseil_classe_dossier_journal WHERE etablissement_id = $1").bind(etab).execute(ent.pool_verif()).await.is_err());
    assert!(sqlx::query("UPDATE ent_conseil_classe_dossier_journal SET appreciation = 'x' WHERE etablissement_id = $1").bind(etab).execute(ent.pool_verif()).await.is_err());

    // Conseil tenu : plus de modification, ni par le service ni par la base ; pas de suppression.
    sqlx::query("UPDATE ent_conseil_classe SET statut = 'tenu' WHERE id = $1").bind(conseil.id).execute(ent.pool_verif()).await.unwrap();
    assert!(ent.decider_conseil_eva_for_actor(etab, dir, "direction", conseil.id, &decision(a, "aucune", "Après coup.")).await.is_err());
    for sql in [
        "UPDATE ent_conseil_classe_dossier SET mention = 'aucune' WHERE conseil_id = $1",
        "DELETE FROM ent_conseil_classe_dossier WHERE conseil_id = $1",
    ] {
        assert!(sqlx::query(sql).bind(conseil.id).execute(ent.pool_verif()).await.is_err(), "{sql} doit être refusé");
    }
    let mention: Option<String> = sqlx::query_scalar("SELECT mention FROM ent_conseil_classe_dossier WHERE conseil_id = $1 AND eleve_id = $2")
        .bind(conseil.id)
        .bind(a)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(mention.as_deref(), Some("felicitations"));
}

#[tokio::test]
async fn un_voeu_portant_un_avis_du_conseil_ne_se_supprime_pas() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let m = monde(&ent, &cast).await;
    let (etab, dir, a) = (m.etab, cast.direction.user_id, m.eleves[0]);
    let conseil = ent
        .creer_conseil_eva_for_actor(etab, dir, "direction", &CreerConseilBody {
            classe_id: m.classe,
            periode_id: m.periode,
            jour: today_utc(),
            heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            lieu: "Salle 12".into(),
        })
        .await
        .unwrap();
    let filiere = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_filiere (id, etablissement_id, code, libelle, created_by_user_id) VALUES ($1,$2,$3,'Seconde générale',$4)")
        .bind(filiere).bind(etab).bind(format!("2GT{}", &filiere.simple().to_string()[..4])).bind(cast.admin.user_id)
        .execute(ent.pool_verif()).await.unwrap();
    let voeu = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_voeu_inscription (id, etablissement_id, eleve_id, filiere_id, rang, annee_scolaire, created_by_user_id) VALUES ($1,$2,$3,$4,1,'2026-2027',$5)")
        .bind(voeu).bind(etab).bind(a).bind(filiere).bind(cast.admin.user_id)
        .execute(ent.pool_verif()).await.unwrap();
    ent.avis_voeu_for_actor(etab, dir, "direction", conseil.id, &AvisVoeuBody { voeu_id: voeu, avis: "favorable".into(), motivation: "Solide".into() }).await.unwrap();
    let r = sqlx::query("DELETE FROM ent_voeu_inscription WHERE id = $1").bind(voeu).execute(ent.pool_verif()).await;
    assert!(r.is_err(), "supprimer un vœu ne doit plus effacer l'avis du conseil");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_orientation_avis WHERE voeu_id = $1").bind(voeu).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn le_bulletin_n_imprime_pas_les_decisions_d_un_conseil_seulement_planifie() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let m = monde(&ent, &cast).await;
    let (etab, dir, a) = (m.etab, cast.direction.user_id, m.eleves[0]);
    let conseil = ent
        .creer_conseil_eva_for_actor(etab, dir, "direction", &CreerConseilBody {
            classe_id: m.classe,
            periode_id: m.periode,
            jour: today_utc(),
            heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            lieu: "Salle 12".into(),
        })
        .await
        .unwrap();
    ent.decider_conseil_eva_for_actor(etab, dir, "direction", conseil.id, &decision(a, "felicitations", "Provisoire.")).await.unwrap();
    crate::tests_evaluations::statut(&ent, &cast, &m, "fermee").await;
    let gen = GenererBulletinsBody { classe_id: m.classe, periode_id: m.periode, motif: None };
    let v1 = ent.generer_bulletins_for_actor(etab, dir, "direction", &gen).await.unwrap();
    let id = v1.bulletins.iter().find(|x| x.eleve_id == a).unwrap().id;
    let detail = ent.bulletin_detail_for_actor(etab, dir, "direction", id).await.unwrap();
    assert!(detail.contenu.conseil.is_none(), "une proposition de mention d'un conseil planifié ne s'imprime pas");
}
