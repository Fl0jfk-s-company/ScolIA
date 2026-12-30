//! Socle 22, lot C3a : synthèses de période. Tests contre la base locale de test (feature `labo`).

use super::*;
use crate::competences_c1::{AjouterElement, CreerReferentiel};
use crate::competences_c2::Positionner;
use crate::competences_c3::ValiderSynthese;
use crate::tests_evaluations::{labo, monde};
use uuid::Uuid;

fn item(code: &str, composante: &str) -> AjouterElement {
    AjouterElement {
        parent_id: None,
        nature: "item".into(),
        code: code.into(),
        libelle_officiel: format!("Officiel {code}"),
        libelle_famille: None,
        composante: Some(composante.into()),
        ordre: None,
        niveaux: vec![],
    }
}

async fn referentiel_maths(ent: &PgEnt, etab: Uuid, dir: Uuid, matiere: Uuid) -> (Uuid, Uuid) {
    let code = format!("S{}", &Uuid::new_v4().simple().to_string()[..6]);
    let r = ent
        .competences_referentiel_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerReferentiel {
                code,
                libelle: "Maths".into(),
                matiere_id: Some(matiere),
                diplome_code: None,
            },
        )
        .await
        .unwrap();
    let v = r.versions[0].id;
    let a = ent
        .competences_element_ajouter_for_actor(etab, dir, "direction", v, item("B1", "msi"))
        .await
        .unwrap();
    let b = ent
        .competences_element_ajouter_for_actor(etab, dir, "direction", v, item("B2", "d2"))
        .await
        .unwrap();
    ent.competences_version_publier_for_actor(etab, dir, "direction", v)
        .await
        .unwrap();
    (a.id, b.id)
}

fn pos(eleve: Uuid, element: Uuid, niveau: &str) -> Positionner {
    Positionner {
        eleve_id: eleve,
        element_id: element,
        date: None,
        statut: "positionne".into(),
        niveau: Some(niveau.into()),
        motif: None,
    }
}

fn valider(
    eleve: Uuid,
    matiere: Uuid,
    periode: Uuid,
    statut: &str,
    niveau: Option<&str>,
) -> ValiderSynthese {
    ValiderSynthese {
        eleve_id: eleve,
        matiere_id: matiere,
        periode_id: periode,
        statut: statut.into(),
        niveau: niveau.map(str::to_string),
    }
}

#[tokio::test]
async fn la_synthese_se_propose_se_valide_et_garde_ses_versions() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof, eleve, maths, periode) = (
        m.etab,
        cast.direction.user_id,
        cast.prof.user_id,
        m.eleves[0],
        m.maths,
        m.periode,
    );
    let (e1, e2) = referentiel_maths(&ent, etab, dir, maths).await;

    // Sans positionnement : pas assez d'éléments, rien d'enregistré.
    let vide = ent
        .competences_synthese_proposer_for_actor(etab, prof, "prof", eleve, maths, periode)
        .await
        .unwrap();
    assert_eq!(vide.rang, None);

    // Deux éléments positionnés dans la période du monde ; le test ne suppose rien sur les dates : on vérifie la cohérence.
    ent.competences_positionner_for_actor(etab, prof, "prof", pos(eleve, e1, "satisfaisante"))
        .await
        .ok();
    ent.competences_positionner_for_actor(etab, prof, "prof", pos(eleve, e2, "tres_bonne"))
        .await
        .ok();
    let prop = ent
        .competences_synthese_proposer_for_actor(etab, prof, "prof", eleve, maths, periode)
        .await
        .unwrap();
    assert_eq!(prop.rang.is_some(), prop.nb_elements >= 2);
    // Le nombre minimum d'éléments réglé pour le niveau est appliqué.
    let regle = |seuil: i16| {
        sqlx::query(
        "INSERT INTO cmp_parametre_annee (id, etablissement_id, annee_id, niveau_id, mode, echelle_code, methode_synthese, seuil_elements, ouverture_bilan_jours, modifie_par)
         SELECT gen_random_uuid(), c.etablissement_id, c.annee_id, c.niveau_id, 'les_deux', 'maitrise', 'plus_recent', $3, 30, $4
           FROM ent_classe c WHERE c.etablissement_id = $1 AND c.id = eva_classe_rattachement($1, $2, (SELECT date_fin FROM ent_note_periode WHERE id = $5), (SELECT date_fin FROM ent_note_periode WHERE id = $5))
         ON CONFLICT (etablissement_id, annee_id, niveau_id) DO UPDATE SET seuil_elements = $3")
        .bind(etab).bind(eleve).bind(seuil).bind(dir).bind(periode).execute(ent.pool_verif())
    };
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES (gen_random_uuid(), $1, 'C3-SEUIL', 'Niveau seuil') ON CONFLICT DO NOTHING")
        .bind(etab).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("UPDATE ent_classe SET niveau_id = (SELECT id FROM ent_niveau WHERE etablissement_id = $1 LIMIT 1)
                  WHERE id = eva_classe_rattachement($1, $2, (SELECT date_fin FROM ent_note_periode WHERE id = $3), (SELECT date_fin FROM ent_note_periode WHERE id = $3)) AND niveau_id IS NULL")
        .bind(etab).bind(eleve).bind(periode).execute(ent.pool_verif()).await.unwrap();
    assert_eq!(
        regle(10).await.unwrap().rows_affected(),
        1,
        "la classe de l'élève a un niveau"
    );
    let exigeant = ent
        .competences_synthese_proposer_for_actor(etab, prof, "prof", eleve, maths, periode)
        .await
        .unwrap();
    assert_eq!(exigeant.rang, None);
    regle(2).await.unwrap();

    // Famille et élève ne valident pas ; niveau sans statut « validé » refusé ; « professeur absent » : direction seulement.
    for role in ["parent", "eleve"] {
        let r = ent
            .competences_synthese_valider_for_actor(
                etab,
                cast.parent_lea.user_id,
                role,
                valider(eleve, maths, periode, "valide", Some("fragile")),
            )
            .await;
        assert!(r.is_err(), "{role}");
    }
    assert!(ent
        .competences_synthese_valider_for_actor(
            etab,
            prof,
            "prof",
            valider(eleve, maths, periode, "non_evalue", Some("fragile"))
        )
        .await
        .is_err());
    assert!(ent
        .competences_synthese_valider_for_actor(
            etab,
            prof,
            "prof",
            valider(eleve, maths, periode, "valide", None)
        )
        .await
        .is_err());
    assert!(ent
        .competences_synthese_valider_for_actor(
            etab,
            prof,
            "prof",
            valider(eleve, maths, periode, "valide", Some("inconnu"))
        )
        .await
        .is_err());
    assert!(matches!(
        ent.competences_synthese_valider_for_actor(
            etab,
            prof,
            "prof",
            valider(eleve, maths, periode, "non_evalue_prof_absent", None)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));

    // Validation, puis changement : version 2, ancienne valeur à l'historique.
    let s1 = ent
        .competences_synthese_valider_for_actor(
            etab,
            prof,
            "prof",
            valider(eleve, maths, periode, "valide", Some("fragile")),
        )
        .await
        .unwrap();
    assert_eq!(
        (s1.version, s1.niveau_code.as_deref()),
        (1, Some("fragile"))
    );
    let s2 = ent
        .competences_synthese_valider_for_actor(
            etab,
            prof,
            "prof",
            valider(eleve, maths, periode, "valide", Some("tres_bonne")),
        )
        .await
        .unwrap();
    assert_eq!(
        (s2.id, s2.version, s2.niveau_code.as_deref()),
        (s1.id, 2, Some("tres_bonne"))
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM cmp_synthese_historique WHERE etablissement_id = $1 AND synthese_id = $2 AND version = 1")
        .bind(etab)
        .bind(s1.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 1);
    // Direction : « non évalué (professeur absent) », sans niveau.
    let absent = ent
        .competences_synthese_valider_for_actor(
            etab,
            dir,
            "direction",
            valider(eleve, maths, periode, "non_evalue_prof_absent", None),
        )
        .await
        .unwrap();
    assert_eq!((absent.version, absent.niveau_code), (3, None));
    assert_eq!(
        ent.competences_syntheses_for_actor(etab, prof, "prof", eleve, periode)
            .await
            .unwrap()
            .len(),
        1
    );

    // La base refuse suppression, changement d'identité et réécriture de l'historique.
    for sql in [
        "DELETE FROM cmp_synthese WHERE etablissement_id = $1",
        "UPDATE cmp_synthese SET eleve_id = gen_random_uuid() WHERE etablissement_id = $1",
        "UPDATE cmp_synthese_historique SET statut = 'valide' WHERE etablissement_id = $1",
        "DELETE FROM cmp_synthese_historique WHERE etablissement_id = $1",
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

    // Appréciations closes (21) : la synthèse ne se modifie plus.
    crate::tests_evaluations::statut(&ent, &cast, &m, "fermee").await;
    assert!(ent
        .competences_synthese_valider_for_actor(
            etab,
            prof,
            "prof",
            valider(eleve, maths, periode, "valide", Some("fragile"))
        )
        .await
        .is_err());
}

#[tokio::test]
async fn la_validation_attend_l_etat_de_la_periode_en_cours_de_changement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, prof, eleve) = (
        m.etab,
        cast.direction.user_id,
        cast.prof.user_id,
        m.eleves[0],
    );
    sqlx::query("SELECT eva_etat_assurer($1, $2, $3)")
        .bind(etab)
        .bind(m.periode_eva)
        .bind(m.classe)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // Les transitions se font un cran à la fois.
    sqlx::query("UPDATE eva_periode_etat SET etat = 'notes_arretees', modifie_par = $4 WHERE etablissement_id = $1 AND periode_id = $2 AND classe_id = $3")
        .bind(etab)
        .bind(m.periode_eva)
        .bind(m.classe)
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // La direction clôt les appréciations, sans avoir encore validé sa transaction.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("UPDATE eva_periode_etat SET etat = 'appreciations_closes', modifie_par = $4 WHERE etablissement_id = $1 AND periode_id = $2 AND classe_id = $3")
        .bind(etab)
        .bind(m.periode_eva)
        .bind(m.classe)
        .bind(dir)
        .execute(&mut *tx)
        .await
        .unwrap();
    let saisie = ent.competences_synthese_valider_for_actor(
        etab,
        prof,
        "prof",
        valider(eleve, m.maths, m.periode, "non_evalue", None),
    );
    tokio::pin!(saisie);
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(700), &mut saisie)
            .await
            .is_err(),
        "la validation doit attendre le verrou"
    );
    tx.commit().await.unwrap();
    assert!(
        matches!(saisie.await, Err(EntDbError::Refus(crate::service::RefusMetier::Conflit, t)) if t.starts_with("appréciations closes"))
    );
}
