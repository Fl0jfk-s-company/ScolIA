//! Socle 34 santé, lot S6 (N-1) : statut vaccinal d'admission (SAN-250, 251), éprouvé contre PostgreSQL (feature
//! `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{cercle, evenements, interdit, labo, refus, INF};
use crate::sante_s6::EnregistrerAdmission;
use chrono::Duration;

fn adm(statut: &str, echeance: Option<chrono::NaiveDate>) -> EnregistrerAdmission {
    EnregistrerAdmission {
        statut: statut.into(),
        echeance,
    }
}

#[tokio::test]
async fn s6_statut_d_admission_ajout_seul_echeances_et_acces() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (inf, _) = cercle(&ent, &cast).await;
    let (dir, prof) = (cast.direction.user_id, cast.profs[0].user_id);
    let parent = cast.eleves[0].parent.user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let pool = ent.pool_verif();
    let (el, el2) = (cast.eleves[1].id, cast.eleves[2].id);

    // Qui : le secrétariat et l'infirmerie écrivent ; la direction lit (elle porte aussi inscriptions.gerer) ; ni professeur ni parent.
    assert!(interdit(
        ent.sante_vaccination_admission_enregistrer_for_actor(
            etab,
            prof,
            "prof",
            el,
            adm("conforme", None)
        )
        .await
    ));
    assert!(interdit(
        ent.sante_vaccination_admission_enregistrer_for_actor(
            etab,
            parent,
            "parent",
            el,
            adm("conforme", None)
        )
        .await
    ));
    // Règles : statut connu, échéance seulement pour le provisoire, 3 mois au plus.
    assert!(refus(
        ent.sante_vaccination_admission_enregistrer_for_actor(etab, inf, INF, el, adm("bof", None))
            .await
    ));
    assert!(refus(
        ent.sante_vaccination_admission_enregistrer_for_actor(
            etab,
            inf,
            INF,
            el,
            adm("provisoire", None)
        )
        .await
    ));
    assert!(refus(
        ent.sante_vaccination_admission_enregistrer_for_actor(
            etab,
            inf,
            INF,
            el,
            adm("conforme", Some(jour))
        )
        .await
    ));
    assert!(refus(
        ent.sante_vaccination_admission_enregistrer_for_actor(
            etab,
            inf,
            INF,
            el,
            adm("provisoire", Some(jour + Duration::days(120)))
        )
        .await
    ));
    assert!(refus(
        ent.sante_vaccination_admission_enregistrer_for_actor(
            etab,
            inf,
            INF,
            el,
            adm("provisoire", Some(jour - Duration::days(1)))
        )
        .await
    ));

    // Un statut remplace l'autre sans l'effacer ; le même statut deux fois est refusé.
    let a = ent
        .sante_vaccination_admission_enregistrer_for_actor(
            etab,
            inf,
            INF,
            el,
            adm("provisoire", Some(jour + Duration::days(5))),
        )
        .await
        .unwrap();
    assert_eq!(
        a.courant.as_ref().map(|c| c.statut.as_str()),
        Some("provisoire")
    );
    assert!(refus(
        ent.sante_vaccination_admission_enregistrer_for_actor(
            etab,
            inf,
            INF,
            el,
            adm("provisoire", Some(jour + Duration::days(5)))
        )
        .await
    ));
    ent.sante_vaccination_admission_enregistrer_for_actor(
        etab,
        inf,
        INF,
        el2,
        adm("non_conforme", None),
    )
    .await
    .unwrap();
    let a = ent
        .sante_vaccination_admission_enregistrer_for_actor(
            etab,
            inf,
            INF,
            el,
            adm("conforme", None),
        )
        .await
        .unwrap();
    assert_eq!(
        (a.courant.unwrap().statut.as_str(), a.historique.len()),
        ("conforme", 2)
    );
    assert!(evenements(&ent, etab, "sante.vaccination_admission").await >= 2);

    // Échéances : la direction lit ; el est conforme (hors liste), el2 non conforme (listé).
    let e = ent
        .sante_vaccination_echeances_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(e
        .iter()
        .any(|x| x.eleve_id == el2 && x.alerte == "non_conforme"));
    assert!(!e.iter().any(|x| x.eleve_id == el));
    assert!(interdit(
        ent.sante_vaccination_echeances_for_actor(etab, prof, "prof")
            .await
    ));
    assert!(ent
        .sante_vaccination_admission_for_actor(etab, dir, "direction", el)
        .await
        .is_ok());
    assert!(interdit(
        ent.sante_vaccination_admission_for_actor(etab, parent, "parent", el)
            .await
    ));

    // Défense en base : ajout seul ; aucune valence stockée.
    assert!(
        sqlx::query("DELETE FROM ent_san_vaccination_admission WHERE eleve_id = $1")
            .bind(el)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_san_vaccination_admission SET statut = 'conforme' WHERE eleve_id = $1"
    )
    .bind(el)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query("INSERT INTO ent_san_vaccination_admission (id, etablissement_id, eleve_id, statut, echeance, saisi_par)
                         VALUES (gen_random_uuid(), $1, $2, 'provisoire', NULL, $3)").bind(etab).bind(el).bind(inf).execute(pool).await.is_err());
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_san_acces WHERE etablissement_id = $1 AND categorie = 'vaccination'")
        .bind(etab).fetch_one(pool).await.unwrap();
    assert!(n >= 2, "lectures tracées : {n}");
}
