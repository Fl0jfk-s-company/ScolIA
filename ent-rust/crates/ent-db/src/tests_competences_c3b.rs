//! Socle 22, lot C3b : éléments du programme travaillés. Contre la base locale de test (feature `labo`).

use crate::competences_c3b::RenseignerElements;
use crate::referentiel_repo::CreerService;
use crate::tests_evaluations::{labo, monde};

fn cmd(m: &crate::tests_evaluations::Monde, texte: &str) -> RenseignerElements {
    RenseignerElements { classe_id: m.classe, matiere_id: m.maths, periode_id: m.periode, texte: texte.into() }
}

#[tokio::test]
async fn les_elements_travailles_se_corrigent_par_version_et_gardent_l_ancien_texte() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let m = monde(&ent, &cast).await;
    let (etab, prof) = (m.etab, cast.prof.user_id);
    let v1 = ent.competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", cmd(&m, "Fractions ; proportionnalité")).await.unwrap();
    assert_eq!(v1.version, 1);
    // Même texte : rien ne change.
    assert_eq!(ent.competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", cmd(&m, "Fractions ; proportionnalité")).await.unwrap().version, 1);
    let v2 = ent.competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", cmd(&m, "Fractions ; proportionnalité ; équations")).await.unwrap();
    assert_eq!((v2.id, v2.version), (v1.id, 2));
    let anciens: Vec<String> = sqlx::query_scalar("SELECT texte FROM cmp_elements_travailles_historique WHERE etablissement_id = $1 AND elements_id = $2")
        .bind(etab)
        .bind(v1.id)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(anciens, vec!["Fractions ; proportionnalité".to_string()]);
    assert_eq!(ent.competences_elements_travailles_for_actor(etab, prof, "prof", m.classe, m.periode).await.unwrap().len(), 1);

    // Bornes, droit, base.
    assert!(ent.competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", cmd(&m, "  ")).await.is_err());
    assert!(ent.competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", cmd(&m, &"x".repeat(601))).await.is_err());
    for role in ["parent", "eleve"] {
        assert!(ent.competences_elements_travailles_renseigner_for_actor(etab, cast.parent_lea.user_id, role, cmd(&m, "Non")).await.is_err(), "{role}");
    }
    for sql in [
        "DELETE FROM cmp_elements_travailles WHERE etablissement_id = $1",
        "UPDATE cmp_elements_travailles SET classe_id = gen_random_uuid() WHERE etablissement_id = $1",
        "UPDATE cmp_elements_travailles_historique SET texte = 'x' WHERE etablissement_id = $1",
        "DELETE FROM cmp_elements_travailles_historique WHERE etablissement_id = $1",
    ] {
        assert!(sqlx::query(sql).bind(etab).execute(ent.pool_verif()).await.is_err(), "{sql} doit être refusé");
    }
    crate::tests_evaluations::statut(&ent, &cast, &m, "fermee").await;
    // Appréciations closes : les éléments travaillés restent modifiables (ils ne se figent qu'au conseil tenu, §8.1).
    assert!(ent.competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", cmd(&m, "Après les appréciations")).await.is_ok());
}

#[tokio::test]
async fn seul_un_professeur_de_la_matiere_renseigne_et_le_texte_est_unique() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let v1 = ent.competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", cmd(&m, "Fractions")).await.unwrap();
    // Professeur de français de la classe, comptable : pas les mathématiques.
    assert!(ent.competences_elements_travailles_renseigner_for_actor(etab, m.autre_prof, "prof", cmd(&m, "Non")).await.is_err());
    assert!(ent.competences_elements_travailles_renseigner_for_actor(etab, cast.compta.user_id, "compta", cmd(&m, "Non")).await.is_err());
    // La direction peut tout : même ligne, nouvelle version.
    let v2 = ent.competences_elements_travailles_renseigner_for_actor(etab, dir, "direction", cmd(&m, "Fractions ; aires")).await.unwrap();
    assert_eq!((v2.id, v2.version, v2.auteur_user_id), (v1.id, 2, dir));
    // Second professeur de la matière : toujours un seul texte.
    ent.referentiel_creer_service(
        "admin",
        etab,
        CreerService { prof_user_id: m.autre_prof, matiere_id: Some(m.maths), classe_id: Some(m.classe), groupe_id: None, professeur_principal: false },
    )
    .await
    .unwrap();
    let v3 = ent.competences_elements_travailles_renseigner_for_actor(etab, m.autre_prof, "prof", cmd(&m, "Fractions ; aires ; volumes")).await.unwrap();
    assert_eq!((v3.id, v3.version, v3.auteur_user_id), (v1.id, 3, m.autre_prof));
    assert_eq!(ent.competences_elements_travailles_for_actor(etab, prof, "prof", m.classe, m.periode).await.unwrap().len(), 1);
}
