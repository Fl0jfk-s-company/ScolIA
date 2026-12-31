//! Socle 50, manques E50-0 et E50-1 : directeur d'école, jours datés, pré-remplissage, lecture par la famille.

use super::*;
use crate::tests_ecole_e0::{annee_depuis_2000, classe, saisie, site};
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use domain_eleve::JoursMasque;
use uuid::Uuid;

fn lundi_passe() -> NaiveDate {
    let mut j = domain_eleve::horloge::jour_paris() - Duration::days(1);
    while j.weekday() != Weekday::Mon {
        j -= Duration::days(1);
    }
    j
}

async fn affecter(ent: &PgEnt, etab: Uuid, classe: Uuid, eleve: Uuid) {
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_classe WHERE id = $1")
        .bind(classe)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    annee_depuis_2000(ent, annee).await;
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, '2000-01-01')",
    )
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .bind(classe)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

#[tokio::test]
async fn le_directeur_professeur_vise_le_cahier_de_son_ecole() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = cast.prof.user_id;
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();
    let c = classe(&ent, etab, s).await;
    let jour = lundi_passe();
    let entree = [EntreeCahierSaisie {
        demi_journee: "matin".into(),
        domaine: "francais".into(),
        contenu: "Lecture".into(),
    }];
    let p = ent
        .ecole_cahier_journal_ecrire_for_actor(
            etab,
            "direction",
            cast.direction.user_id,
            c,
            jour,
            &entree,
        )
        .await
        .unwrap();
    // Un professeur qui ne dirige pas l'école ne vise pas.
    assert!(matches!(
        ent.ecole_cahier_journal_viser_for_actor(etab, "prof", prof, p.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let mut profil = saisie(s, "elementaire");
    profil.directeur_user_id = Some(prof);
    ent.ecole_profil_poser_for_actor(etab, "direction", profil)
        .await
        .unwrap();
    let lue = ent
        .ecole_cahier_journal_lire(etab, "prof", prof, c, jour)
        .await
        .unwrap()
        .unwrap();
    assert!(lue.peut_viser);
    assert!(
        ent.ecole_cahier_journal_viser_for_actor(etab, "prof", prof, p.id)
            .await
            .unwrap()
            .visee
    );
    assert!(
        !ent.ecole_cahier_journal_rouvrir_for_actor(etab, "prof", prof, p.id)
            .await
            .unwrap()
            .visee
    );
    let pdf = ent
        .ecole_cahier_journal_pdf_for_actor(etab, "prof", prof, c, jour, jour)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}

#[tokio::test]
async fn absence_annoncee_pre_remplie_jours_dates_et_lecture_famille() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let user = cast.cpe.user_id;
    let parent = cast.parent_lea.user_id;
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();
    let c = classe(&ent, etab, s).await;
    affecter(&ent, etab, c, lea).await;
    affecter(&ent, etab, c, tom).await;
    let lundi = lundi_passe();
    let mercredi = lundi - Duration::days(5);

    // Jours datés : le mercredi est refusé, puis accepté à partir du nouveau rythme.
    assert!(ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, mercredi, "matin")
        .await
        .is_err());
    let jours = JoursMasque {
        lun: true,
        mar: true,
        mer: true,
        jeu: true,
        ven: true,
        sam: false,
        dim: false,
    };
    ent.ecole_rythme_poser_for_actor(
        etab,
        "direction",
        user,
        s,
        RythmeSaisi {
            a_partir_du: mercredi,
            jours,
        },
    )
    .await
    .unwrap();
    assert!(ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, mercredi, "matin")
        .await
        .is_ok());

    ent.declarer_absence_famille(
        parent,
        "parent",
        crate::DeclarerAbsence {
            etablissement_id: etab,
            eleve_id: lea,
            debut_jour: lundi,
            debut_heure: None,
            fin_jour: lundi,
            fin_heure: None,
            motif: "maladie".into(),
            commentaire: None,
            declarant_nom: None,
            declarant_qualite: None,
            piece_document_id: None,
        },
    )
    .await
    .unwrap();
    let a = ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, lundi, "matin")
        .await
        .unwrap();
    let ligne = a
        .lignes
        .iter()
        .find(|l| l.eleve_id == lea)
        .expect("ligne pré-remplie");
    assert_eq!(
        (ligne.statut.as_str(), ligne.motif.as_str()),
        ("absent", "maladie")
    );
    assert!(a.lignes.iter().all(|l| l.eleve_id != tom));

    // La famille ne voit rien avant la clôture, puis seulement son enfant.
    let vide = ent
        .ecole_appels_famille_for_actor(etab, parent, "parent", lea, lundi, lundi)
        .await
        .unwrap();
    assert!(vide.is_empty());
    let saisie_tom = [LigneAppelSaisie {
        eleve_id: tom,
        statut: "present".into(),
        heure_arrivee: None,
        motif: None,
    }];
    ent.ecole_appel_saisir_for_actor(etab, "direction", user, a.id, &saisie_tom)
        .await
        .unwrap();
    ent.ecole_appel_cloturer_for_actor(etab, "direction", user, a.id)
        .await
        .unwrap();
    let vue = ent
        .ecole_appels_famille_for_actor(etab, parent, "parent", lea, lundi, lundi)
        .await
        .unwrap();
    assert_eq!(vue.len(), 1);
    assert_eq!(vue[0].statut, "absent");
    assert!(ent
        .ecole_appels_famille_for_actor(etab, parent, "parent", tom, lundi, lundi)
        .await
        .is_err());
}
