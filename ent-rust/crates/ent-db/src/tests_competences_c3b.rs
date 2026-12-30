//! Socle 22, lot C3b : éléments du programme travaillés. Contre la base locale de test (feature `labo`).

use crate::competences_c3b::RenseignerElements;
use crate::referentiel_repo::CreerService;
use crate::service::{EntDbError, RefusMetier};
use crate::tests_evaluations::{labo, monde};
use uuid::Uuid;

fn corr(m: &crate::tests_evaluations::Monde, texte: &str, version: i32) -> RenseignerElements {
    RenseignerElements {
        version_attendue: Some(version),
        ..cmd(m, texte)
    }
}

fn cmd(m: &crate::tests_evaluations::Monde, texte: &str) -> RenseignerElements {
    RenseignerElements {
        classe_id: m.classe,
        matiere_id: m.maths,
        periode_id: m.periode,
        texte: texte.into(),
        version_attendue: None,
    }
}

#[tokio::test]
async fn les_elements_travailles_se_corrigent_par_version_et_gardent_l_ancien_texte() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof) = (m.etab, cast.prof.user_id);
    let v1 = ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            prof,
            "prof",
            cmd(&m, "Fractions ; proportionnalité"),
        )
        .await
        .unwrap();
    assert_eq!(v1.version, 1);
    // Même texte : rien ne change.
    assert_eq!(
        ent.competences_elements_travailles_renseigner_for_actor(
            etab,
            prof,
            "prof",
            corr(&m, "Fractions ; proportionnalité", 1)
        )
        .await
        .unwrap()
        .version,
        1
    );
    let v2 = ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            prof,
            "prof",
            corr(&m, "Fractions ; proportionnalité ; équations", 1),
        )
        .await
        .unwrap();
    assert_eq!((v2.id, v2.version), (v1.id, 2));
    let anciens: Vec<String> = sqlx::query_scalar("SELECT texte FROM cmp_elements_travailles_historique WHERE etablissement_id = $1 AND elements_id = $2")
        .bind(etab)
        .bind(v1.id)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(anciens, vec!["Fractions ; proportionnalité".to_string()]);
    assert_eq!(
        ent.competences_elements_travailles_for_actor(etab, prof, "prof", m.classe, m.periode)
            .await
            .unwrap()
            .len(),
        1
    );

    // Bornes, droit, base.
    assert!(ent
        .competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", cmd(&m, "  "))
        .await
        .is_err());
    assert!(ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            prof,
            "prof",
            cmd(&m, &"x".repeat(601))
        )
        .await
        .is_err());
    for role in ["parent", "eleve"] {
        assert!(
            ent.competences_elements_travailles_renseigner_for_actor(
                etab,
                cast.parent_lea.user_id,
                role,
                cmd(&m, "Non")
            )
            .await
            .is_err(),
            "{role}"
        );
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
    assert!(ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            prof,
            "prof",
            corr(&m, "Après les appréciations", 2)
        )
        .await
        .is_ok());
}

#[tokio::test]
async fn seul_un_professeur_de_la_matiere_renseigne_et_le_texte_est_unique() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let v1 = ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            prof,
            "prof",
            cmd(&m, "Fractions"),
        )
        .await
        .unwrap();
    // Professeur de français de la classe, comptable : pas les mathématiques.
    assert!(ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            m.autre_prof,
            "prof",
            cmd(&m, "Non")
        )
        .await
        .is_err());
    assert!(ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            cast.compta.user_id,
            "compta",
            cmd(&m, "Non")
        )
        .await
        .is_err());
    // La direction peut tout : même ligne, nouvelle version.
    let v2 = ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            dir,
            "direction",
            corr(&m, "Fractions ; aires", 1),
        )
        .await
        .unwrap();
    assert_eq!((v2.id, v2.version, v2.auteur_user_id), (v1.id, 2, dir));
    // Second professeur de la matière : toujours un seul texte.
    ent.referentiel_creer_service(
        "admin",
        etab,
        CreerService {
            prof_user_id: m.autre_prof,
            matiere_id: Some(m.maths),
            classe_id: Some(m.classe),
            groupe_id: None,
            professeur_principal: false,
        },
    )
    .await
    .unwrap();
    let v3 = ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            m.autre_prof,
            "prof",
            corr(&m, "Fractions ; aires ; volumes", 2),
        )
        .await
        .unwrap();
    assert_eq!(
        (v3.id, v3.version, v3.auteur_user_id),
        (v1.id, 3, m.autre_prof)
    );
    assert_eq!(
        ent.competences_elements_travailles_for_actor(etab, prof, "prof", m.classe, m.periode)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn un_texte_modifie_entre_temps_ne_s_ecrase_pas() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let ecrire = |acteur: Uuid, role: &'static str, c: RenseignerElements| {
        ent.competences_elements_travailles_renseigner_for_actor(etab, acteur, role, c)
    };
    let conflit = |r: Result<_, EntDbError>| matches!(r.map(|_: crate::competences_c3b::ElementsTravaillesVue| ()), Err(EntDbError::Refus(RefusMetier::Conflit, t)) if t.starts_with("texte modifié entre-temps"));
    // Corriger un texte qui n'existe pas.
    assert!(conflit(ecrire(prof, "prof", corr(&m, "Rien", 1)).await));
    // Deux créations simultanées : une seule passe.
    let (a, b) = tokio::join!(
        ecrire(prof, "prof", cmd(&m, "Premier")),
        ecrire(dir, "direction", cmd(&m, "Second"))
    );
    assert_eq!([&a, &b].iter().filter(|r| r.is_ok()).count(), 1);
    assert!(conflit(if a.is_ok() { b } else { a }));
    let v2 = ecrire(dir, "direction", corr(&m, "Direction", 1))
        .await
        .unwrap();
    // Le professeur n'a pas vu la version 2 : ni avec l'ancienne version, ni comme une création.
    assert!(conflit(
        ecrire(prof, "prof", corr(&m, "Écrasement", 1)).await
    ));
    assert!(conflit(ecrire(prof, "prof", cmd(&m, "Écrasement")).await));
    let lu = ent
        .competences_elements_travailles_for_actor(etab, prof, "prof", m.classe, m.periode)
        .await
        .unwrap();
    assert_eq!(
        (lu[0].texte.as_str(), lu[0].version),
        ("Direction", v2.version)
    );
}

#[tokio::test]
async fn un_groupe_inter_classes_ouvre_l_ecriture_et_la_lecture_a_ses_classes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof) = (m.etab, m.autre_prof);
    let sel = Uuid::new_v4().simple().to_string()[..6].to_string();
    let mut classes = Vec::new();
    for l in ["X", "Y", "Z"] {
        let c = ent
            .referentiel_creer_classe(
                "admin",
                etab,
                Some(m.annee_eva),
                &format!("{l}-{sel}"),
                Some(l),
                Some("4EME"),
            )
            .await
            .unwrap();
        classes.push(c.id);
    }
    let g = ent
        .referentiel_creer_groupe(
            "admin",
            etab,
            Some(m.annee_eva),
            &format!("G-{sel}"),
            None,
            None,
        )
        .await
        .unwrap();
    for c in &classes[..2] {
        sqlx::query("INSERT INTO ent_groupe_classe (etablissement_id, groupe_id, classe_id) VALUES ($1, $2, $3)")
            .bind(etab)
            .bind(g.id)
            .bind(c)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    ent.referentiel_creer_service(
        "admin",
        etab,
        CreerService {
            prof_user_id: prof,
            matiere_id: Some(m.maths),
            classe_id: None,
            groupe_id: Some(g.id),
            professeur_principal: false,
        },
    )
    .await
    .unwrap();
    let pour = |classe: Uuid| RenseignerElements {
        classe_id: classe,
        ..cmd(&m, "Groupe")
    };
    for c in &classes[..2] {
        ent.competences_elements_travailles_renseigner_for_actor(etab, prof, "prof", pour(*c))
            .await
            .unwrap();
        assert_eq!(
            ent.competences_elements_travailles_for_actor(etab, prof, "prof", *c, m.periode)
                .await
                .unwrap()
                .len(),
            1
        );
    }
    // La classe qui n'est pas d'origine du groupe : ni écriture ni lecture.
    assert!(matches!(
        ent.competences_elements_travailles_renseigner_for_actor(
            etab,
            prof,
            "prof",
            pour(classes[2])
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert!(matches!(
        ent.competences_elements_travailles_for_actor(etab, prof, "prof", classes[2], m.periode)
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
}

#[tokio::test]
async fn le_co_enseignant_lit_tant_qu_il_intervient() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, co) = (
        m.etab,
        cast.prof.user_id,
        cast.profs
            .iter()
            .map(|p| p.user_id)
            .find(|u| *u != cast.prof.user_id && *u != m.autre_prof)
            .unwrap_or(cast.cpe.user_id),
    );
    let role = "prof";
    ent.competences_elements_travailles_renseigner_for_actor(
        etab,
        prof,
        "prof",
        cmd(&m, "Fractions"),
    )
    .await
    .unwrap();
    let refuse = |r: Result<Vec<crate::competences_c3b::ElementsTravaillesVue>, EntDbError>| {
        matches!(
            r,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        )
    };
    assert!(refuse(
        ent.competences_elements_travailles_for_actor(etab, co, role, m.classe, m.periode)
            .await
    ));
    let agent = crate::tests_competences_c7b::agent_de(&ent, etab, co).await;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_service_intervenant (id, etablissement_id, service_id, agent_id, nature, du, saisie)
         VALUES ($1, $2, $3, $4, 'co_enseignant', ent_aujourdhui_etab($2) - 30, true)",
    )
    .bind(id)
    .bind(etab)
    .bind(m.s_maths)
    .bind(agent)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        ent.competences_elements_travailles_for_actor(etab, co, role, m.classe, m.periode)
            .await
            .unwrap()
            .len(),
        1
    );
    ent.competences_elements_travailles_renseigner_for_actor(
        etab,
        co,
        role,
        corr(&m, "Fractions ; aires", 1),
    )
    .await
    .unwrap();
    // Intervention terminée depuis plus de 7 jours : plus de lecture.
    sqlx::query("UPDATE ent_service_intervenant SET au = ent_aujourdhui_etab($1) - 10 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(refuse(
        ent.competences_elements_travailles_for_actor(etab, co, role, m.classe, m.periode)
            .await
    ));
}

#[tokio::test]
async fn une_periode_d_une_autre_annee_est_refusee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof) = (m.etab, cast.prof.user_id);
    let debut: chrono::NaiveDate = sqlx::query_scalar(
        "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(m.annee_eva)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let ancienne = ent
        .creer_note_periode(domain_eleve::CreerNotePeriode {
            etablissement_id: etab,
            code: format!("V{}", &Uuid::new_v4().simple().to_string()[..6]),
            libelle: "Année passée".into(),
            date_debut: debut - chrono::Duration::days(200),
            date_fin: debut - chrono::Duration::days(100),
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id;
    let r = ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            prof,
            "prof",
            RenseignerElements {
                periode_id: ancienne,
                ..cmd(&m, "Hier")
            },
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, t)) if t.starts_with("période d'une autre année"))
    );
    assert!(ent
        .competences_elements_travailles_renseigner_for_actor(
            etab,
            prof,
            "prof",
            cmd(&m, "Aujourd'hui")
        )
        .await
        .is_ok());
}
