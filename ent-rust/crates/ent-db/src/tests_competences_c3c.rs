//! Socle 22, lot C3c : projets (EPI, AP, parcours). Contre la base locale de test (feature `labo`).

use crate::competences_c3c::{DeclarerProjet, RattacherEleve};
use crate::service::{EntDbError, RefusMetier};
use crate::tests_evaluations::{labo, monde};
use uuid::Uuid;

fn projet(m: &crate::tests_evaluations::Monde, nature: &str) -> DeclarerProjet {
    DeclarerProjet {
        annee_id: m.annee_eva,
        nature: nature.into(),
        thematique: Some("Transition écologique".into()),
        intitule: "Potager du collège".into(),
        description: String::new(),
        du: domain_eleve::debut_annee_scolaire(domain_eleve::horloge::jour_paris())
            + chrono::Duration::days(14),
        au: None,
        cours_ids: vec![m.cours_maths],
    }
}

#[tokio::test]
async fn les_projets_se_declarent_se_rattachent_et_ne_se_suppriment_pas() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof) = (m.etab, cast.prof.user_id);
    let p = ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", projet(&m, "epi"))
        .await
        .unwrap();
    assert_eq!((p.nature.as_str(), p.cours_ids.len()), ("epi", 1));
    // Nature inconnue, dates inversées, cours d'ailleurs, rôle sans droit.
    assert!(ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", projet(&m, "inconnu"))
        .await
        .is_err());
    let mut inv = projet(&m, "ap");
    inv.au = Some(inv.du - chrono::Duration::days(1));
    assert!(ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", inv)
        .await
        .is_err());
    let mut autre = projet(&m, "ap");
    autre.cours_ids = vec![Uuid::new_v4()];
    assert!(ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", autre)
        .await
        .is_err());
    assert!(ent
        .competences_projet_declarer_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            projet(&m, "epi")
        )
        .await
        .is_err());

    // Rattachement : idempotent, borné par les dates du projet.
    let eleve = m.eleves[0];
    let du = p.du;
    let r1 = ent
        .competences_projet_rattacher_for_actor(
            etab,
            prof,
            "prof",
            RattacherEleve {
                projet_id: p.id,
                eleve_id: eleve,
                du,
                au: None,
            },
        )
        .await
        .unwrap();
    let r2 = ent
        .competences_projet_rattacher_for_actor(
            etab,
            prof,
            "prof",
            RattacherEleve {
                projet_id: p.id,
                eleve_id: eleve,
                du,
                au: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(r1.id, r2.id);
    assert!(ent
        .competences_projet_rattacher_for_actor(
            etab,
            prof,
            "prof",
            RattacherEleve {
                projet_id: p.id,
                eleve_id: eleve,
                du: du - chrono::Duration::days(5),
                au: None
            }
        )
        .await
        .is_err());
    assert_eq!(
        ent.competences_projets_eleve_for_actor(etab, prof, "prof", eleve)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        ent.competences_projets_annee_for_actor(etab, "prof", m.annee_eva)
            .await
            .unwrap()
            .len(),
        1
    );

    // Clôture ; après clôture, un rattachement hors dates est refusé.
    let fin = du + chrono::Duration::days(30);
    assert_eq!(
        ent.competences_projet_clore_for_actor(etab, prof, "prof", p.id, fin)
            .await
            .unwrap()
            .au,
        Some(fin)
    );
    assert!(ent
        .competences_projet_rattacher_for_actor(
            etab,
            prof,
            "prof",
            RattacherEleve {
                projet_id: p.id,
                eleve_id: eleve,
                du: fin + chrono::Duration::days(1),
                au: None
            }
        )
        .await
        .is_err());

    for sql in [
        "DELETE FROM cmp_projet WHERE etablissement_id = $1",
        "DELETE FROM cmp_projet_eleve WHERE etablissement_id = $1",
        "UPDATE cmp_projet SET annee_id = gen_random_uuid() WHERE etablissement_id = $1",
        "UPDATE cmp_projet_eleve SET eleve_id = gen_random_uuid() WHERE etablissement_id = $1",
        "UPDATE cmp_projet_cours SET cours_id = gen_random_uuid() WHERE etablissement_id = $1",
    ] {
        assert!(
            sqlx::query(sql)
                .bind(etab)
                .execute(ent.pool_verif())
                .await
                .is_err(),
            "{sql} doit être refusé"
        );
    }
}

fn rattachement(
    projet_id: Uuid,
    eleve_id: Uuid,
    du: chrono::NaiveDate,
    au: Option<chrono::NaiveDate>,
) -> RattacherEleve {
    RattacherEleve {
        projet_id,
        eleve_id,
        du,
        au,
    }
}

#[tokio::test]
async fn la_cloture_garde_qui_et_quand_et_ne_se_rouvre_pas() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir, eleve) = (
        m.etab,
        cast.prof.user_id,
        cast.direction.user_id,
        m.eleves[0],
    );
    let p = ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", projet(&m, "epi"))
        .await
        .unwrap();
    let du = p.du;
    let jours = chrono::Duration::days;
    ent.competences_projet_rattacher_for_actor(
        etab,
        prof,
        "prof",
        rattachement(p.id, eleve, du, None),
    )
    .await
    .unwrap();
    // Un rattachement commencé après la date demandée bloque la clôture.
    ent.competences_projet_rattacher_for_actor(
        etab,
        prof,
        "prof",
        rattachement(p.id, m.eleves[1], du + jours(20), None),
    )
    .await
    .unwrap();
    assert!(ent
        .competences_projet_clore_for_actor(etab, prof, "prof", p.id, du + jours(10))
        .await
        .is_err());
    let fin = du + jours(30);
    ent.competences_projet_clore_for_actor(etab, prof, "prof", p.id, fin)
        .await
        .unwrap();
    let (par, date): (Option<Uuid>, bool) = sqlx::query_as("SELECT clos_par, clos_le IS NOT NULL FROM cmp_projet WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(p.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!((par, date), (Some(prof), true));
    // Pas de réouverture, même par la direction ; la même clôture répétée passe.
    assert!(ent
        .competences_projet_clore_for_actor(etab, prof, "prof", p.id, fin + jours(10))
        .await
        .is_err());
    assert!(ent
        .competences_projet_clore_for_actor(etab, dir, "direction", p.id, fin + jours(10))
        .await
        .is_err());
    assert!(ent
        .competences_projet_clore_for_actor(etab, prof, "prof", p.id, fin)
        .await
        .is_ok());
    let r = ent
        .competences_projet_rattacher_for_actor(
            etab,
            prof,
            "prof",
            rattachement(p.id, eleve, du, None),
        )
        .await
        .unwrap();
    assert_eq!(
        r.au,
        Some(fin),
        "sans fin demandée, le rattachement reste borné"
    );
    assert!(ent
        .competences_projet_rattacher_for_actor(
            etab,
            prof,
            "prof",
            rattachement(p.id, eleve, du, Some(fin + jours(5)))
        )
        .await
        .is_err());
    for sql in [
        "UPDATE cmp_projet SET au = au + 1 WHERE etablissement_id = $1",
        "UPDATE cmp_projet SET clos_le = NULL, clos_par = NULL WHERE etablissement_id = $1",
        "UPDATE cmp_projet_eleve SET au = NULL WHERE etablissement_id = $1",
    ] {
        assert!(
            sqlx::query(sql)
                .bind(etab)
                .execute(ent.pool_verif())
                .await
                .is_err(),
            "{sql} doit être refusé"
        );
    }
}

#[tokio::test]
async fn un_rattachement_termine_ne_se_rouvre_pas() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, eleve) = (m.etab, cast.prof.user_id, m.eleves[0]);
    let p = ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", projet(&m, "ap"))
        .await
        .unwrap();
    let du = p.du;
    let fin = du + chrono::Duration::days(10);
    ent.competences_projet_rattacher_for_actor(
        etab,
        prof,
        "prof",
        rattachement(p.id, eleve, du, Some(fin)),
    )
    .await
    .unwrap();
    assert!(ent
        .competences_projet_rattacher_for_actor(
            etab,
            prof,
            "prof",
            rattachement(p.id, eleve, du, None)
        )
        .await
        .is_err());
    assert!(ent
        .competences_projet_rattacher_for_actor(
            etab,
            prof,
            "prof",
            rattachement(p.id, eleve, du, Some(fin + chrono::Duration::days(1)))
        )
        .await
        .is_err());
}

#[tokio::test]
async fn declarer_clore_et_lire_les_projets_sont_reserves() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir, compta) = (
        m.etab,
        cast.prof.user_id,
        cast.direction.user_id,
        cast.compta.user_id,
    );
    assert!(ent
        .competences_projet_declarer_for_actor(etab, compta, "compta", projet(&m, "epi"))
        .await
        .is_err());
    let p = ent
        .competences_projet_declarer_for_actor(etab, dir, "direction", projet(&m, "epi"))
        .await
        .unwrap();
    let fin = p.du + chrono::Duration::days(30);
    // Ni le comptable, ni un professeur étranger aux cours du projet.
    assert!(ent
        .competences_projet_clore_for_actor(etab, compta, "compta", p.id, fin)
        .await
        .is_err());
    assert!(ent
        .competences_projet_clore_for_actor(etab, m.autre_prof, "prof", p.id, fin)
        .await
        .is_err());
    assert!(ent
        .competences_projets_eleve_for_actor(etab, compta, "compta", m.eleves[0])
        .await
        .is_err());
    // Professeur d'un des cours, sans en être l'auteur.
    assert!(ent
        .competences_projet_clore_for_actor(etab, prof, "prof", p.id, fin)
        .await
        .is_ok());
    // La direction clôt le projet d'un professeur.
    let q = ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", projet(&m, "ap"))
        .await
        .unwrap();
    assert!(ent
        .competences_projet_clore_for_actor(etab, dir, "direction", q.id, fin)
        .await
        .is_ok());
}

#[tokio::test]
async fn les_projets_d_un_eleve_sans_doublon_et_avec_les_fiches_absorbees() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let (garde, absorbe) = (m.eleves[0], m.eleves[1]);
    let p = ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", projet(&m, "epi"))
        .await
        .unwrap();
    let q = ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", projet(&m, "ap"))
        .await
        .unwrap();
    let du = p.du;
    let jours = chrono::Duration::days;
    ent.competences_projet_rattacher_for_actor(
        etab,
        prof,
        "prof",
        rattachement(p.id, garde, du, Some(du + jours(5))),
    )
    .await
    .unwrap();
    ent.competences_projet_rattacher_for_actor(
        etab,
        prof,
        "prof",
        rattachement(p.id, garde, du + jours(10), None),
    )
    .await
    .unwrap();
    ent.competences_projet_rattacher_for_actor(
        etab,
        prof,
        "prof",
        rattachement(q.id, absorbe, du, None),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.competences_projets_eleve_for_actor(etab, dir, "direction", garde)
            .await
            .unwrap()
            .len(),
        1
    );
    sqlx::query("UPDATE ent_eleve SET fusionne_dans = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(absorbe)
        .bind(garde)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        ent.competences_projets_eleve_for_actor(etab, dir, "direction", garde)
            .await
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn les_dates_d_un_projet_restent_dans_l_annee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof) = (m.etab, cast.prof.user_id);
    let (debut, fin): (chrono::NaiveDate, chrono::NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(m.annee_eva)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let jour = chrono::Duration::days(1);
    let avec = |du, au| DeclarerProjet {
        du,
        au,
        ..projet(&m, "epi")
    };
    for (du, au) in [
        (debut - jour, None),
        (fin + jour, None),
        (debut, Some(fin + jour)),
    ] {
        let r = ent
            .competences_projet_declarer_for_actor(etab, prof, "prof", avec(du, au))
            .await;
        assert!(
            matches!(
                r,
                Err(EntDbError::Refus(
                    RefusMetier::Invalide,
                    "les dates du projet sortent de l'année scolaire"
                ))
            ),
            "{du} {au:?}"
        );
    }
    assert!(ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", avec(debut, Some(fin)))
        .await
        .is_ok());
    let p = ent
        .competences_projet_declarer_for_actor(etab, prof, "prof", avec(debut, None))
        .await
        .unwrap();
    let r = ent
        .competences_projet_clore_for_actor(etab, prof, "prof", p.id, fin + jour)
        .await;
    assert!(matches!(
        r,
        Err(EntDbError::Refus(
            RefusMetier::Invalide,
            "la date de clôture sort de l'année scolaire"
        ))
    ));
    assert_eq!(
        ent.competences_projet_clore_for_actor(etab, prof, "prof", p.id, fin)
            .await
            .unwrap()
            .au,
        Some(fin)
    );
}

#[tokio::test]
async fn la_lecture_des_projets_d_un_eleve_suit_la_garde_du_rattachement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, eleve) = (m.etab, m.eleves[0]);
    for (acteur, role) in [
        (cast.cpe.user_id, "cpe"),
        (cast.administratif.user_id, "administratif"),
        (cast.parent_lea.user_id, "parent"),
    ] {
        let r = ent
            .competences_projets_eleve_for_actor(etab, acteur, role, eleve)
            .await;
        assert!(
            matches!(
                r,
                Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
            ),
            "{role}"
        );
    }
    assert!(ent
        .competences_projets_eleve_for_actor(etab, cast.direction.user_id, "direction", eleve)
        .await
        .is_ok());
    assert!(ent
        .competences_projets_eleve_for_actor(etab, cast.admin.user_id, "admin", eleve)
        .await
        .is_ok());
}
