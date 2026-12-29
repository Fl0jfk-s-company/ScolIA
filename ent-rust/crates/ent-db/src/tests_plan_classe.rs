//! Plan de classe (N5), contre la base locale de test (feature `labo`). Sous-module de `tests_cahier` (fixture `Fx`).

use super::*;
use ent_db_noyau::erreurs::RefusMetier;
use ent_types::plan_classe::*;

async fn cours_a(fx: &Fx) -> Uuid {
    sqlx::query_scalar("SELECT cours_id FROM ent_service_enseignement WHERE id = $1")
        .bind(fx.service_a)
        .fetch_one(fx.ent.pool())
        .await
        .unwrap()
}

fn corps(version: i32, places: &[(i16, i16, Uuid)]) -> PlanClasseBody {
    PlanClasseBody {
        rangees: 3,
        colonnes: 4,
        version,
        places: places
            .iter()
            .map(|&(rang, colonne, eleve_id)| PlacePlanDto {
                rang,
                colonne,
                eleve_id,
            })
            .collect(),
    }
}

#[tokio::test]
async fn le_professeur_place_ses_eleves_et_la_direction_lit() {
    let Some(fx) = fixture().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let cours = cours_a(&fx).await;
    let vide = fx.ent.plan_classe_lire(&fx.prof(), cours).await.unwrap();
    assert_eq!(
        (vide.version, vide.places.len(), vide.modifiable),
        (0, 0, true)
    );
    let presents: Vec<Uuid> = vide.eleves.iter().map(|e| e.id).collect();
    assert!(presents.contains(&fx.x.id) && presents.contains(&fx.w.id));
    assert!(
        !presents.contains(&fx.y.id),
        "un élève d'une autre classe n'est pas proposé"
    );

    let plan = fx
        .ent
        .plan_classe_enregistrer(
            &fx.prof(),
            cours,
            corps(0, &[(1, 1, fx.x.id), (1, 2, fx.w.id)]),
        )
        .await
        .unwrap();
    assert_eq!(
        (plan.version, plan.rangees, plan.colonnes, plan.places.len()),
        (1, 3, 4, 2)
    );

    let echange = fx
        .ent
        .plan_classe_enregistrer(
            &fx.prof(),
            cours,
            corps(1, &[(1, 1, fx.w.id), (1, 2, fx.x.id)]),
        )
        .await
        .unwrap();
    assert_eq!(echange.version, 2);
    assert_eq!(echange.places[0].eleve_id, fx.w.id);

    let lu = fx
        .ent
        .plan_classe_lire(&fx.direction(), cours)
        .await
        .unwrap();
    assert!(!lu.modifiable);
    assert_eq!(lu.places, echange.places);

    // Une fiche protégée ne se lit pas ici pour qui ne la voit pas ; son professeur garde son plan.
    let (etab, cpe) = (fx.cast.etablissement_id, fx.cast.cpe.user_id);
    crate::tests_paie_rh1::donner(&fx.ent, etab, cpe, &["cahier.lire"]).await;
    let avant = fx.ent.plan_classe_lire(&fx.cpe(), cours).await.unwrap();
    assert!(avant.eleves.iter().any(|e| e.id == fx.x.id));
    crate::tests_eleve_revue_securite::proteger(&fx.ent, &fx.cast, fx.x.id, &[]).await;
    let apres = fx.ent.plan_classe_lire(&fx.cpe(), cours).await.unwrap();
    assert!(apres.eleves.iter().all(|e| e.id != fx.x.id));
    assert!(apres.places.iter().all(|p| p.eleve_id != fx.x.id));
    let prof = fx.ent.plan_classe_lire(&fx.prof(), cours).await.unwrap();
    assert!(prof.places.iter().any(|p| p.eleve_id == fx.x.id));
}

#[tokio::test]
async fn refus_du_plan_de_classe() {
    let Some(fx) = fixture().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let cours = cours_a(&fx).await;
    let enregistrer = |acteur, b| fx.ent.plan_classe_enregistrer(acteur, cours, b);
    let prof = fx.prof();
    for b in [
        corps(0, &[(1, 1, fx.y.id)]),
        corps(0, &[(1, 1, fx.x.id), (1, 1, fx.w.id)]),
        corps(0, &[(1, 1, fx.x.id), (2, 2, fx.x.id)]),
        corps(0, &[(4, 1, fx.x.id)]),
        PlanClasseBody {
            rangees: 13,
            ..corps(0, &[])
        },
    ] {
        assert!(matches!(
            enregistrer(&prof, b).await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    enregistrer(&prof, corps(0, &[])).await.unwrap();
    for version in [0, 7] {
        assert!(matches!(
            enregistrer(&prof, corps(version, &[])).await,
            Err(EntDbError::Refus(RefusMetier::Conflit, _))
        ));
    }
    let autre = fx.prof2();
    let eleve = fx.eleve(&fx.x);
    let direction = fx.direction();
    for a in [&autre, &eleve, &direction] {
        assert!(matches!(
            enregistrer(a, corps(1, &[])).await,
            Err(EntDbError::Forbidden)
        ));
    }
    for a in [&autre, &eleve] {
        assert!(matches!(
            fx.ent.plan_classe_lire(a, cours).await,
            Err(EntDbError::Forbidden)
        ));
    }
    assert!(matches!(
        fx.ent.plan_classe_lire(&prof, Uuid::new_v4()).await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
}
