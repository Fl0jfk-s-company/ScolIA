//! Performance sans changement de comportement : génération des séances par lots (UNNEST) et inscription de comptes en
//! parallèle. Base locale de test (`ENT_DATABASE_URL`).

use super::*;
use chrono::{Datelike, Duration, NaiveTime};
use domain_eleve::today_utc;
use ent_auth::Role;
use uuid::Uuid;

#[tokio::test]
async fn la_generation_par_lots_cree_puis_ne_change_plus_rien() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let mut ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    ent.install_brain_p0();
    let cast = ent.seed_labo_cast().await.expect("seed cast");
    let e = cast.etablissement_id;
    let a = Acteur {
        etablissement_id: e,
        user_id: cast.administratif.user_id,
        role: Role::Administratif.as_str(),
    };
    crate::tests_edt_t1_t2::ecarter_creneaux_du_jeu_d_essai(&ent, &cast).await;
    let annee = ent.referentiel_annee_courante_assuree(e).await.unwrap();
    ent.ref_amorcer_grille(&a).await.unwrap();
    let mut lundi = today_utc().clamp(annee.date_debut, annee.date_fin);
    lundi += Duration::days((8 - lundi.weekday().number_from_monday() as i64) % 7);
    let (du, au) = (lundi, (lundi + Duration::days(399)).min(annee.date_fin));
    // 5 jours × 11 heures = 55 créneaux hebdomadaires : plusieurs lots d'écriture sur une grande plage.
    for jour in 1..=5i16 {
        for h in 7..18u32 {
            sqlx::query(
                "INSERT INTO ent_edt_creneau (id, etablissement_id, classe, matiere_libelle, prof_user_id,
                        jour_semaine, heure_debut, heure_fin, salle)
                 VALUES ($1,$2,'4B','Maths',$3,$4,$5,$6,'B12')",
            )
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(cast.prof.user_id)
            .bind(jour)
            .bind(NaiveTime::from_hms_opt(h, 0, 0).unwrap())
            .bind(NaiveTime::from_hms_opt(h, 50, 0).unwrap())
            .execute(ent.pool())
            .await
            .unwrap();
        }
    }
    let r1 = ent
        .ref_generer_seances(&a, annee.id, Some(du), Some(au))
        .await
        .unwrap();
    let en_base: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_edt_seance WHERE etablissement_id = $1 AND annee_id = $2
            AND jour BETWEEN $3 AND $4 AND statut <> 'retiree' AND creneau_id IN
            (SELECT id FROM ent_edt_creneau WHERE etablissement_id = $1 AND classe = '4B' AND salle = 'B12')",
    )
    .bind(e)
    .bind(annee.id)
    .bind(du)
    .bind(au)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert!(
        r1.creees >= en_base && en_base > 0,
        "créées {} / en base {en_base}",
        r1.creees
    );
    // Rejouer ne crée rien et ne réécrit rien (idempotent).
    let r2 = ent
        .ref_generer_seances(&a, annee.id, Some(du), Some(au))
        .await
        .unwrap();
    assert_eq!((r2.creees, r2.mises_a_jour), (0, 0));
}

#[tokio::test]
async fn l_inscription_en_lot_garde_l_ordre_et_isole_les_echecs() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let mut ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    ent.install_brain_p0();
    let cast = ent.seed_labo_cast().await.expect("seed cast");
    let e = cast.etablissement_id;
    let sel = Uuid::new_v4().simple().to_string();
    let item = |n: &str, mdp: &str, role: &str| {
        (
            format!("{n}.{sel}@lot.test"),
            mdp.to_string(),
            Some(format!("Nom {n}")),
            e,
            role.to_string(),
        )
    };
    let items = vec![
        item("a", "MotDePasse-Solide1!", "parent"),
        item("b", "court", "parent"), // mot de passe refusé
        item("c", "MotDePasse-Solide1!", "inconnu"), // rôle refusé
        item("a", "MotDePasse-Solide1!", "parent"), // même courriel qu'en tête : refusé
        item("d", "MotDePasse-Solide1!", "eleve"),
    ];
    let r = ent.register_users(&items).await;
    assert_eq!(r.len(), 5);
    assert_eq!(r[0].as_ref().unwrap().email, items[0].0);
    assert!(r[1].is_err() && r[2].is_err() && r[3].is_err());
    assert_eq!(r[4].as_ref().unwrap().email, items[4].0);
    // Les comptes créés se connectent avec leur mot de passe.
    ent.login(&items[0].0, &items[0].1, e)
        .await
        .expect("connexion a");
    ent.login(&items[4].0, &items[4].1, e)
        .await
        .expect("connexion d");
    // Même résultat que l'inscription unitaire.
    let seul = ent
        .register_user(
            &format!("e.{sel}@lot.test"),
            "MotDePasse-Solide1!",
            Some("E"),
            e,
            "parent",
        )
        .await
        .unwrap();
    assert_eq!(seul.email, format!("e.{sel}@lot.test"));
}
