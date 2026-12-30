//! Socle 50, lot E50-5 : équipe d'une classe et portée « ma classe », contre la base locale (feature `labo`).

use super::*;
use crate::tests_ecole_e0::{classe, saisie, site};
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use uuid::Uuid;

fn lundi_passe() -> NaiveDate {
    let mut j = domain_eleve::horloge::jour_paris() - Duration::days(1);
    while j.weekday() != Weekday::Mon {
        j -= Duration::days(1);
    }
    j
}

fn membre(user: Uuid, f: &str, du: NaiveDate, au: Option<NaiveDate>) -> MembreEquipeSaisi {
    MembreEquipeSaisi {
        user_id: user,
        fonction: f.into(),
        du,
        au,
    }
}

#[tokio::test]
async fn portee_ma_classe_pour_le_professeur_des_ecoles() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (direction, titulaire, autre, remplacante) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();
    let c = classe(&ent, etab, s).await;
    let lundi = lundi_passe();
    let debut = lundi - Duration::days(30);

    // Seule la gestion du référentiel affecte ; fonction et dates contrôlées ; classe hors école refusée.
    assert!(matches!(
        ent.ecole_equipe_affecter_for_actor(
            etab,
            "prof",
            titulaire,
            c,
            membre(titulaire, "titulaire", debut, None)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .ecole_equipe_affecter_for_actor(
            etab,
            "direction",
            direction,
            c,
            membre(titulaire, "directeur", debut, None)
        )
        .await
        .is_err());
    assert!(ent
        .ecole_equipe_affecter_for_actor(
            etab,
            "direction",
            direction,
            c,
            membre(
                titulaire,
                "titulaire",
                debut,
                Some(debut - Duration::days(1))
            )
        )
        .await
        .is_err());
    assert!(ent
        .ecole_equipe_affecter_for_actor(
            etab,
            "direction",
            direction,
            Uuid::new_v4(),
            membre(titulaire, "titulaire", debut, None)
        )
        .await
        .is_err());

    // Avant affectation, le professeur n'a aucune portée sur la classe.
    assert!(matches!(
        ent.ecole_appel_ouvrir_for_actor(etab, "prof", titulaire, c, lundi, "matin")
            .await,
        Err(EntDbError::Forbidden)
    ));
    let m = ent
        .ecole_equipe_affecter_for_actor(
            etab,
            "direction",
            direction,
            c,
            membre(titulaire, "titulaire", debut, None),
        )
        .await
        .unwrap();
    // Un seul titulaire à la fois, mais remplaçante et ATSEM s'ajoutent.
    assert!(matches!(
        ent.ecole_equipe_affecter_for_actor(
            etab,
            "direction",
            direction,
            c,
            membre(autre, "titulaire", debut, None)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    ent.ecole_equipe_affecter_for_actor(
        etab,
        "direction",
        direction,
        c,
        membre(
            remplacante,
            "remplacant",
            debut,
            Some(debut + Duration::days(5)),
        ),
    )
    .await
    .unwrap();
    ent.ecole_equipe_affecter_for_actor(
        etab,
        "direction",
        direction,
        c,
        membre(autre, "atsem", debut, None),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.ecole_equipe_lister(etab, "direction", c)
            .await
            .unwrap()
            .len(),
        3
    );
    assert!(matches!(
        ent.ecole_equipe_lister(etab, "parent", c).await,
        Err(EntDbError::Forbidden)
    ));

    // La classe tenue par l'équipe figure dans « mes classes », sans service d'enseignement ; pas pour l'ATSEM.
    // Une année propre à ce test : `classes_du_prof` ne retient qu'une année, celle qui couvre le jour demandé.
    let jour = NaiveDate::from_ymd_opt(2077, 10, 4).unwrap();
    sqlx::query("UPDATE ent_annee_scolaire SET date_debut = '2077-09-01', date_fin = '2078-06-30' WHERE id = (SELECT annee_id FROM ent_classe WHERE id = $1)")
        .bind(c)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .classes_du_prof(etab, titulaire, jour)
        .await
        .unwrap()
        .iter()
        .any(|k| k.id == c));
    assert!(ent
        .classes_du_prof(etab, autre, jour)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .ecole_prof_tient_la_classe(etab, "prof", titulaire, c, jour)
        .await
        .unwrap());
    assert!(!ent
        .ecole_prof_tient_la_classe(etab, "prof", autre, c, jour)
        .await
        .unwrap());
    sqlx::query("UPDATE ent_annee_scolaire SET date_debut = '2090-09-01', date_fin = '2091-06-30' WHERE id = (SELECT annee_id FROM ent_classe WHERE id = $1)")
        .bind(c)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    // Le titulaire fait l'appel et écrit le cahier journal de sa classe ; ni l'ATSEM, ni la remplaçante hors dates,
    // ni un professeur non affecté.
    let a = ent
        .ecole_appel_ouvrir_for_actor(etab, "prof", titulaire, c, lundi, "matin")
        .await
        .unwrap();
    assert!(matches!(
        ent.ecole_appel_ouvrir_for_actor(etab, "prof", autre, c, lundi, "matin")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.ecole_appel_ouvrir_for_actor(etab, "prof", remplacante, c, lundi, "matin")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.ecole_appel_saisir_for_actor(etab, "prof", remplacante, a.id, &[])
            .await,
        Err(EntDbError::Forbidden) | Err(EntDbError::Refus(..))
    ));
    ent.ecole_cahier_journal_ecrire_for_actor(
        etab,
        "prof",
        titulaire,
        c,
        lundi,
        &[EntreeCahierSaisie {
            demi_journee: "matin".into(),
            domaine: "francais".into(),
            contenu: "Lecture".into(),
        }],
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.ecole_cahier_journal_ecrire_for_actor(
            etab,
            "prof",
            autre,
            c,
            lundi,
            &[EntreeCahierSaisie {
                demi_journee: "matin".into(),
                domaine: "arts".into(),
                contenu: "x".into()
            }]
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .ecole_cahier_journal_lire(etab, "prof", titulaire, c, lundi)
        .await
        .unwrap()
        .is_some());
    assert!(matches!(
        ent.ecole_cahier_journal_lire(etab, "prof", autre, c, lundi)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // La direction garde sa portée d'établissement.
    ent.ecole_appel_ouvrir_for_actor(etab, "direction", direction, c, lundi, "apres_midi")
        .await
        .unwrap();

    // Annulée, l'affectation ne donne plus rien ; une seconde annulation est refusée ; la ligne reste (jamais supprimée).
    assert!(matches!(
        ent.ecole_equipe_annuler_for_actor(etab, "prof", titulaire, m.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.ecole_equipe_annuler_for_actor(etab, "direction", direction, m.id)
        .await
        .unwrap();
    assert!(matches!(
        ent.ecole_equipe_annuler_for_actor(etab, "direction", direction, m.id)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(matches!(
        ent.ecole_appel_ouvrir_for_actor(etab, "prof", titulaire, c, lundi, "matin")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        sqlx::query("DELETE FROM ent_ecole_classe_equipe WHERE id = $1")
            .bind(m.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

/// Le professeur des écoles suit les élèves de sa classe (messagerie, mots, suivi) ; l'ATSEM et un autre non.
#[tokio::test]
async fn le_titulaire_suit_les_eleves_de_sa_classe() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (direction, titulaire, atsem) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();
    let c = classe(&ent, etab, s).await;
    sqlx::query("UPDATE ent_annee_scolaire SET date_debut = '2000-01-01' WHERE id = (SELECT annee_id FROM ent_classe WHERE id = $1)")
        .bind(c)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let eleve = cast.eleve_lea_id;
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
         SELECT gen_random_uuid(), etablissement_id, annee_id, $2, id, '2001-01-01' FROM ent_classe WHERE id = $1",
    )
    .bind(c)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let jour = lundi_passe();
    let debut = jour - Duration::days(30);
    assert!(!ent
        .prof_suit_eleve_le(etab, titulaire, eleve, jour)
        .await
        .unwrap());
    ent.ecole_equipe_affecter_for_actor(
        etab,
        "direction",
        direction,
        c,
        membre(titulaire, "titulaire", debut, None),
    )
    .await
    .unwrap();
    ent.ecole_equipe_affecter_for_actor(
        etab,
        "direction",
        direction,
        c,
        membre(atsem, "atsem", debut, None),
    )
    .await
    .unwrap();
    assert!(ent
        .prof_suit_eleve_le(etab, titulaire, eleve, jour)
        .await
        .unwrap());
    assert!(ent
        .eleves_suivis_par_prof(etab, titulaire, jour)
        .await
        .unwrap()
        .contains(&eleve));
    assert!(!ent
        .prof_suit_eleve_le(etab, atsem, eleve, jour)
        .await
        .unwrap());
    assert!(!ent
        .prof_suit_eleve_le(etab, titulaire, eleve, debut - Duration::days(1))
        .await
        .unwrap());

    // Élève sorti, affectation à la classe restée ouverte : plus suivi à partir du jour de sortie.
    sqlx::query("UPDATE ent_eleve SET date_sortie = $2 WHERE id = $1")
        .bind(eleve)
        .bind(jour)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(!ent
        .prof_suit_eleve_le(etab, titulaire, eleve, jour)
        .await
        .unwrap());
    assert!(!ent
        .eleves_suivis_par_prof(etab, titulaire, jour)
        .await
        .unwrap()
        .contains(&eleve));
    assert!(ent
        .prof_suit_eleve_le(etab, titulaire, eleve, jour - Duration::days(1))
        .await
        .unwrap());
    // Année scolaire de la classe finie : l'équipe sans date de fin n'ouvre plus rien.
    sqlx::query("UPDATE ent_eleve SET date_sortie = NULL WHERE id = $1")
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_annee_scolaire SET date_fin = $2 WHERE id = (SELECT annee_id FROM ent_classe WHERE id = $1)")
        .bind(c)
        .bind(jour - Duration::days(1))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(!ent
        .prof_suit_eleve_le(etab, titulaire, eleve, jour)
        .await
        .unwrap());
    assert!(!ent
        .eleves_suivis_par_prof(etab, titulaire, jour)
        .await
        .unwrap()
        .contains(&eleve));
}
