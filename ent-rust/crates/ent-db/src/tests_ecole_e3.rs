//! Socle 50, lot E50-3 : livret scolaire du premier degré, contre la base locale (feature `labo`).

use super::*;
use crate::tests_ecole_e0::{classe, saisie, site};
use crate::tests_evaluations::labo;
use uuid::Uuid;

fn pos(d: &str, m: &str) -> PositionLivret {
    PositionLivret { domaine: d.into(), maitrise: m.into() }
}

#[tokio::test]
async fn livret_positions_domaines_du_cycle_visa_et_gel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire")).await.unwrap();
    let c = classe(&ent, etab, s).await;
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_classe WHERE id = $1").bind(c).fetch_one(ent.pool_verif()).await.unwrap();
    crate::tests_ecole_e0::annee_depuis_2000(&ent, annee).await;
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, '2000-01-01')",
    )
    .bind(etab)
    .bind(annee)
    .bind(lea)
    .bind(c)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let user = Uuid::new_v4();

    // Sans niveaux posés sur la classe : refus.
    assert!(ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T1", &[pos("francais", "atteints")]).await.is_err());
    let ce2 = sqlx::query_scalar::<_, Uuid>("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES (gen_random_uuid(), $1, $2, $2) ON CONFLICT (etablissement_id, code) DO UPDATE SET code = EXCLUDED.code RETURNING id")
        .bind(etab).bind("CE2").fetch_one(ent.pool_verif()).await.unwrap();
    ent.classe_niveaux_poser_for_actor(etab, "direction", c, &[ce2]).await.unwrap();

    // Droits.
    assert!(matches!(ent.ecole_livret_positionner_for_actor(etab, "parent", user, annee, lea, "T1", &[pos("francais", "atteints")]).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.ecole_livret_lire(etab, "parent", user, annee, lea, "T1").await, Err(EntDbError::Forbidden)));
    // Refus de saisie : période, maîtrise, domaine du cycle 1 pour un CE2.
    assert!(ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T4", &[pos("francais", "atteints")]).await.is_err());
    assert!(ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T1", &[pos("francais", "bien")]).await.is_err());
    assert!(ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T1", &[pos("langage", "atteints")]).await.is_err());

    // Le professeur titulaire écrit et lit le livret de sa classe ; un professeur non affecté est refusé ; aucun
    // des deux ne vise.
    let (titulaire, autre) = (Uuid::new_v4(), Uuid::new_v4());
    ent.ecole_equipe_affecter_for_actor(etab, "direction", user, c, MembreEquipeSaisi { user_id: titulaire, fonction: "titulaire".into(), du: chrono::NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(), au: None }).await.unwrap();
    ent.ecole_livret_positionner_for_actor(etab, "prof", titulaire, annee, lea, "T3", &[pos("francais", "atteints")]).await.unwrap();
    ent.ecole_livret_apprecier_for_actor(etab, "prof", titulaire, annee, lea, "T3", "Bon trimestre.").await.unwrap();
    assert!(ent.ecole_livret_lire(etab, "prof", titulaire, annee, lea, "T3").await.is_ok());
    assert!(matches!(ent.ecole_livret_positionner_for_actor(etab, "prof", autre, annee, lea, "T3", &[pos("arts", "atteints")]).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.ecole_livret_apprecier_for_actor(etab, "prof", autre, annee, lea, "T3", "x").await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.ecole_livret_lire(etab, "prof", autre, annee, lea, "T3").await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.ecole_livret_viser_for_actor(etab, "prof", titulaire, annee, lea, "T3").await, Err(EntDbError::Forbidden)));

    // Domaines attendus au cycle 2 ; visa refusé tant que c'est incomplet.
    let l = ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T1", &[pos("francais", "partiellement_atteints")]).await.unwrap();
    assert!(l.domaines_attendus.contains(&"francais".to_string()) && !l.domaines_attendus.contains(&"langage".to_string()));
    assert!(matches!(ent.ecole_livret_viser_for_actor(etab, "direction", user, annee, lea, "T1").await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    // Dernier gagne sur un même domaine.
    let l = ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T1", &[pos("francais", "atteints")]).await.unwrap();
    assert_eq!(l.positions.iter().filter(|p| p.domaine == "francais").count(), 1);
    let tout: Vec<PositionLivret> = l.domaines_attendus.iter().map(|d| pos(d, "atteints")).collect();
    ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T1", &tout).await.unwrap();
    // Appréciation obligatoire et courte.
    assert!(matches!(ent.ecole_livret_viser_for_actor(etab, "direction", user, annee, lea, "T1").await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    assert!(ent.ecole_livret_apprecier_for_actor(etab, "direction", user, annee, lea, "T1", &"x".repeat(601)).await.is_err());
    ent.ecole_livret_apprecier_for_actor(etab, "direction", user, annee, lea, "T1", "Trimestre solide.").await.unwrap();

    // Visa : la période est figée, y compris pour la base ; une autre période reste libre.
    let v = ent.ecole_livret_viser_for_actor(etab, "direction", user, annee, lea, "T1").await.unwrap();
    assert!(v.vise);
    assert!(matches!(ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T1", &[pos("arts", "depasses")]).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    assert!(matches!(ent.ecole_livret_apprecier_for_actor(etab, "direction", user, annee, lea, "T1", "Autre").await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    assert!(sqlx::query("UPDATE ent_ecole_livret_position SET maitrise = 'depasses' WHERE eleve_id = $1 AND periode = 'T1'").bind(lea).execute(ent.pool_verif()).await.is_err());
    assert!(sqlx::query("DELETE FROM ent_ecole_livret_periode WHERE eleve_id = $1").bind(lea).execute(ent.pool_verif()).await.is_err());
    ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T2", &[pos("arts", "atteints")]).await.unwrap();
    // Réouverture puis nouvelle modification.
    assert!(matches!(ent.ecole_livret_rouvrir_for_actor(etab, "parent", annee, lea, "T1").await, Err(EntDbError::Forbidden)));
    assert!(!ent.ecole_livret_rouvrir_for_actor(etab, "direction", annee, lea, "T1").await.unwrap().vise);
    ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "T1", &[pos("arts", "depasses")]).await.unwrap();
}
