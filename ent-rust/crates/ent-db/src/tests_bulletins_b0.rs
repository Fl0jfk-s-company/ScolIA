//! Socle 23, lot B0 : la décision du conseil garde ses valeurs remplacées (BD1), se verrouille une fois le conseil tenu, et
//! un vœu portant un avis du conseil ne se supprime pas (BD5). Contre la base locale de test (feature `labo`).

use crate::service::{EntDbError, PgEnt};
use crate::tests_evaluations::{labo, monde, Monde};
use domain_eleve::{today_utc, DomainError};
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
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, a) = (m.etab, cast.direction.user_id, m.eleves[0]);
    let conseil = ent
        .creer_conseil_eva_for_actor(
            etab,
            dir,
            "direction",
            &CreerConseilBody {
                classe_id: m.classe,
                periode_id: m.periode,
                jour: today_utc(),
                heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
                lieu: "Salle 12".into(),
            },
        )
        .await
        .unwrap();
    ent.decider_conseil_eva_for_actor(
        etab,
        dir,
        "direction",
        conseil.id,
        &decision(a, "encouragements", "Bon trimestre."),
    )
    .await
    .unwrap();
    // Même valeur redéposée : rien à journaliser.
    ent.decider_conseil_eva_for_actor(
        etab,
        dir,
        "direction",
        conseil.id,
        &decision(a, "encouragements", "Bon trimestre."),
    )
    .await
    .unwrap();
    ent.decider_conseil_eva_for_actor(
        etab,
        dir,
        "direction",
        conseil.id,
        &decision(a, "felicitations", "Très bon trimestre."),
    )
    .await
    .unwrap();
    let journal: Vec<(Option<String>, String)> = sqlx::query_as(
        "SELECT mention, appreciation FROM ent_conseil_classe_dossier_journal WHERE etablissement_id = $1 AND conseil_id = $2 AND eleve_id = $3 ORDER BY remplace_le",
    )
    .bind(etab)
    .bind(conseil.id)
    .bind(a)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        journal,
        vec![(Some("encouragements".into()), "Bon trimestre.".into())],
        "l'ancienne valeur est au journal, une seule fois"
    );
    assert!(sqlx::query(
        "DELETE FROM ent_conseil_classe_dossier_journal WHERE etablissement_id = $1"
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(sqlx::query("UPDATE ent_conseil_classe_dossier_journal SET appreciation = 'x' WHERE etablissement_id = $1").bind(etab).execute(ent.pool_verif()).await.is_err());

    // Conseil tenu : plus de modification, ni par le service ni par la base ; pas de suppression.
    sqlx::query("UPDATE ent_conseil_classe SET statut = 'tenu' WHERE id = $1")
        .bind(conseil.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .decider_conseil_eva_for_actor(
            etab,
            dir,
            "direction",
            conseil.id,
            &decision(a, "aucune", "Après coup.")
        )
        .await
        .is_err());
    for sql in [
        "UPDATE ent_conseil_classe_dossier SET mention = 'aucune' WHERE conseil_id = $1",
        "DELETE FROM ent_conseil_classe_dossier WHERE conseil_id = $1",
    ] {
        assert!(
            sqlx::query(sql)
                .bind(conseil.id)
                .execute(ent.pool_verif())
                .await
                .is_err(),
            "{sql} doit être refusé"
        );
    }
    let mention: Option<String> = sqlx::query_scalar(
        "SELECT mention FROM ent_conseil_classe_dossier WHERE conseil_id = $1 AND eleve_id = $2",
    )
    .bind(conseil.id)
    .bind(a)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(mention.as_deref(), Some("felicitations"));
}

#[tokio::test]
async fn un_voeu_portant_un_avis_du_conseil_ne_se_supprime_pas() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, a) = (m.etab, cast.direction.user_id, m.eleves[0]);
    let conseil = ent
        .creer_conseil_eva_for_actor(
            etab,
            dir,
            "direction",
            &CreerConseilBody {
                classe_id: m.classe,
                periode_id: m.periode,
                jour: today_utc(),
                heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
                lieu: "Salle 12".into(),
            },
        )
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
    ent.avis_voeu_for_actor(
        etab,
        dir,
        "direction",
        conseil.id,
        &AvisVoeuBody {
            voeu_id: voeu,
            avis: "favorable".into(),
            motivation: "Solide".into(),
        },
    )
    .await
    .unwrap();
    let r = sqlx::query("DELETE FROM ent_voeu_inscription WHERE id = $1")
        .bind(voeu)
        .execute(ent.pool_verif())
        .await;
    assert!(
        r.is_err(),
        "supprimer un vœu ne doit plus effacer l'avis du conseil"
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_orientation_avis WHERE voeu_id = $1")
        .bind(voeu)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn le_bulletin_n_imprime_pas_les_decisions_d_un_conseil_seulement_planifie() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, a) = (m.etab, cast.direction.user_id, m.eleves[0]);
    let conseil = ent
        .creer_conseil_eva_for_actor(
            etab,
            dir,
            "direction",
            &CreerConseilBody {
                classe_id: m.classe,
                periode_id: m.periode,
                jour: today_utc(),
                heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
                lieu: "Salle 12".into(),
            },
        )
        .await
        .unwrap();
    ent.decider_conseil_eva_for_actor(
        etab,
        dir,
        "direction",
        conseil.id,
        &decision(a, "felicitations", "Provisoire."),
    )
    .await
    .unwrap();
    crate::tests_evaluations::statut(&ent, &cast, &m, "fermee").await;
    let gen = GenererBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
        motif: None,
        sans_conseil: false,
    };
    let v1 = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen)
        .await
        .unwrap();
    assert!(
        v1.conseil_non_tenu,
        "le rapport dit que le conseil n'est pas tenu"
    );
    let id = v1.bulletins.iter().find(|x| x.eleve_id == a).unwrap().id;
    let detail = ent
        .bulletin_detail_for_actor(etab, dir, "direction", id)
        .await
        .unwrap();
    assert!(
        detail.contenu.conseil.is_none(),
        "une proposition de mention d'un conseil planifié ne s'imprime pas"
    );
}

/// Un conseil de la classe du monde, daté du premier jour de la période (jamais du jour réel).
async fn conseil_planifie(ent: &PgEnt, m: &Monde, dir: Uuid) -> ConseilDto {
    let jour = ent.eva_periode(m.etab, m.periode).await.unwrap().date_debut;
    ent.creer_conseil_eva_for_actor(
        m.etab,
        dir,
        "direction",
        &CreerConseilBody {
            classe_id: m.classe,
            periode_id: m.periode,
            jour,
            heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            lieu: "Salle 12".into(),
        },
    )
    .await
    .unwrap()
}

async fn vu(ent: &PgEnt, m: &Monde, dir: Uuid, conseil: Uuid) -> TenirConseilBody {
    let p = ent
        .preparation_conseil_for_actor(m.etab, dir, "direction", conseil)
        .await
        .unwrap();
    TenirConseilBody {
        decisions_le: p.decisions_le,
    }
}

async fn tenues_au_journal(ent: &PgEnt, m: &Monde, conseil: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND aggregate_id = $2 AND type = 'conseil.tenu'")
        .bind(m.etab)
        .bind(conseil)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn tenir_le_conseil_fige_les_decisions_et_les_imprime_au_bulletin() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, a, b) = (m.etab, cast.direction.user_id, m.eleves[0], m.eleves[1]);
    let conseil = conseil_planifie(&ent, &m, dir).await;
    let vide = vu(&ent, &m, dir, conseil.id).await;
    assert_eq!(vide.decisions_le, None);
    ent.decider_conseil_eva_for_actor(
        etab,
        dir,
        "direction",
        conseil.id,
        &decision(a, "felicitations", "Très bon trimestre."),
    )
    .await
    .unwrap();

    // Une décision enregistrée depuis l'affichage : conflit, rien n'est figé.
    assert!(matches!(
        ent.tenir_conseil_eva_for_actor(etab, dir, "direction", conseil.id, &vide)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert_eq!(tenues_au_journal(&ent, &m, conseil.id).await, 0);

    // Double clic : les deux appels aboutissent, un seul événement ; un troisième, avec une lecture périmée, aussi.
    let lu = vu(&ent, &m, dir, conseil.id).await;
    let (x, y) = tokio::join!(
        ent.tenir_conseil_eva_for_actor(etab, dir, "direction", conseil.id, &lu),
        ent.tenir_conseil_eva_for_actor(etab, dir, "direction", conseil.id, &lu),
    );
    assert_eq!(
        (x.unwrap().statut.as_str(), y.unwrap().statut.as_str()),
        ("tenu", "tenu")
    );
    assert_eq!(
        ent.tenir_conseil_eva_for_actor(etab, dir, "direction", conseil.id, &vide)
            .await
            .unwrap()
            .statut,
        "tenu"
    );
    assert_eq!(tenues_au_journal(&ent, &m, conseil.id).await, 1);

    // Décision prise : figée, avec un conflit lisible ; identique : acceptée ; première décision d'un autre élève : acceptée.
    assert!(matches!(
        ent.decider_conseil_eva_for_actor(
            etab,
            dir,
            "direction",
            conseil.id,
            &decision(a, "aucune", "Après coup.")
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    ent.decider_conseil_eva_for_actor(
        etab,
        dir,
        "direction",
        conseil.id,
        &decision(a, "felicitations", "Très bon trimestre."),
    )
    .await
    .unwrap();
    ent.decider_conseil_eva_for_actor(
        etab,
        dir,
        "direction",
        conseil.id,
        &decision(b, "encouragements", "Continue."),
    )
    .await
    .unwrap();

    crate::tests_evaluations::statut(&ent, &cast, &m, "fermee").await;
    let gen = GenererBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
        motif: None,
        sans_conseil: false,
    };
    let v1 = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen)
        .await
        .unwrap();
    assert!(!v1.conseil_non_tenu);
    let id = v1.bulletins.iter().find(|x| x.eleve_id == a).unwrap().id;
    let detail = ent
        .bulletin_detail_for_actor(etab, dir, "direction", id)
        .await
        .unwrap();
    assert_eq!(
        detail.contenu.conseil.unwrap().mention.as_deref(),
        Some("felicitations")
    );
}

#[tokio::test]
async fn tenir_le_conseil_est_reserve_a_la_direction_et_au_professeur_principal() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir) = (m.etab, cast.direction.user_id);
    let conseil = conseil_planifie(&ent, &m, dir).await;
    let lu = vu(&ent, &m, dir, conseil.id).await;
    // `autre_prof` enseigne dans la classe sans en être professeur principal ; le CPE a `conseils.gerer`. Les deux voies refusent.
    for (acteur, role) in [
        (m.autre_prof, "prof"),
        (cast.cpe.user_id, "cpe"),
        (cast.parent_lea.user_id, "parent"),
    ] {
        assert!(
            matches!(
                ent.tenir_conseil_eva_for_actor(etab, acteur, role, conseil.id, &lu)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "route EVA : {role}"
        );
        assert!(
            matches!(
                ent.tenir_conseil_classe_for_actor(etab, role, conseil.id, acteur)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "voie historique : {role}"
        );
    }
    // Un autre établissement ne voit pas ce conseil.
    assert!(matches!(
        ent.tenir_conseil_eva_for_actor(Uuid::new_v4(), dir, "direction", conseil.id, &lu)
            .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    assert_eq!(tenues_au_journal(&ent, &m, conseil.id).await, 0);
    // Le professeur principal le tient ; la voie historique est alors sans effet et sans second événement.
    let tenu = ent
        .tenir_conseil_eva_for_actor(etab, cast.prof.user_id, "prof", conseil.id, &lu)
        .await
        .unwrap();
    assert_eq!(tenu.statut, "tenu");
    ent.tenir_conseil_classe_for_actor(etab, "direction", conseil.id, dir)
        .await
        .unwrap();
    assert_eq!(tenues_au_journal(&ent, &m, conseil.id).await, 1);

    // Un conseil annulé ne se tient pas.
    let annule = conseil_planifie(&ent, &m, dir).await;
    sqlx::query("UPDATE ent_conseil_classe SET statut = 'annule' WHERE id = $1")
        .bind(annule.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(matches!(
        ent.tenir_conseil_eva_for_actor(etab, dir, "direction", annule.id, &lu)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
}
