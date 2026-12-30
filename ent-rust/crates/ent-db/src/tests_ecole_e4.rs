//! Socle 50, lot E50-4 : export ONDE, contre la base locale (feature `labo`).

use super::*;
use crate::tests_ecole_e0::{classe, saisie, site};
use crate::tests_evaluations::labo;
use chrono::NaiveDate;
use uuid::Uuid;

fn j(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

#[tokio::test]
async fn export_onde_effectifs_admissions_radiations_et_journal() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();
    let c = classe(&ent, etab, s).await;
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_classe WHERE id = $1")
        .bind(c)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let user = Uuid::new_v4();
    // Léa : présente toute l'année ; Tom : admis le 2090-10-01, parti le 2091-02-28.
    for (e, debut, fin) in [
        (lea, "2090-09-01", None),
        (tom, "2090-10-01", Some("2091-02-28")),
    ] {
        sqlx::query(
            "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut, date_fin)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, $5::date, $6::date)",
        )
        .bind(etab).bind(annee).bind(e).bind(c).bind(debut).bind(fin)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    // Droits et refus.
    assert!(matches!(
        ent.ecole_onde_exporter_for_actor(
            etab,
            "parent",
            user,
            s,
            "effectifs",
            j("2090-09-01"),
            j("2090-11-01")
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .ecole_onde_exporter_for_actor(
            etab,
            "direction",
            user,
            s,
            "tout",
            j("2090-09-01"),
            j("2090-11-01")
        )
        .await
        .is_err());
    assert!(ent
        .ecole_onde_exporter_for_actor(
            etab,
            "direction",
            user,
            s,
            "effectifs",
            j("2090-11-01"),
            j("2090-09-01")
        )
        .await
        .is_err());
    assert!(ent
        .ecole_onde_exporter_for_actor(
            etab,
            "direction",
            user,
            Uuid::new_v4(),
            "effectifs",
            j("2090-09-01"),
            j("2090-11-01")
        )
        .await
        .is_err());

    // Effectifs au 2090-11-01 : Léa et Tom ; l'en-tête est versionné et chaque classe n'apparaît qu'une fois par élève.
    let e = ent
        .ecole_onde_exporter_for_actor(
            etab,
            "direction",
            user,
            s,
            "effectifs",
            j("2090-11-01"),
            j("2090-11-01"),
        )
        .await
        .unwrap();
    assert_eq!(e.version, "scolia-onde-2");
    assert_eq!(e.nb_lignes, 2);
    assert!(e.csv.starts_with("ine;nom;prenom;"));
    // Effectifs après le départ de Tom : Léa seule.
    assert_eq!(
        ent.ecole_onde_exporter_for_actor(
            etab,
            "direction",
            user,
            s,
            "effectifs",
            j("2091-03-15"),
            j("2091-03-15")
        )
        .await
        .unwrap()
        .nb_lignes,
        1
    );
    // Admissions de l'automne : Léa (1er sept.) et Tom (1er oct.) ; d'octobre seulement : Tom.
    assert_eq!(
        ent.ecole_onde_exporter_for_actor(
            etab,
            "direction",
            user,
            s,
            "admissions",
            j("2090-09-01"),
            j("2090-12-31")
        )
        .await
        .unwrap()
        .nb_lignes,
        2
    );
    assert_eq!(
        ent.ecole_onde_exporter_for_actor(
            etab,
            "direction",
            user,
            s,
            "admissions",
            j("2090-10-01"),
            j("2090-10-31")
        )
        .await
        .unwrap()
        .nb_lignes,
        1
    );
    // Radiations de février : Tom ; d'autres mois : aucune.
    assert_eq!(
        ent.ecole_onde_exporter_for_actor(
            etab,
            "direction",
            user,
            s,
            "radiations",
            j("2091-02-01"),
            j("2091-02-28")
        )
        .await
        .unwrap()
        .nb_lignes,
        1
    );
    assert_eq!(
        ent.ecole_onde_exporter_for_actor(
            etab,
            "direction",
            user,
            s,
            "radiations",
            j("2091-03-01"),
            j("2091-03-31")
        )
        .await
        .unwrap()
        .nb_lignes,
        0
    );
    // La classe n'a pas de niveau posé : anomalie signalée pour chaque ligne, sans exclure l'élève.
    assert!(e.anomalies.iter().any(|a| a.code == "niveau_absent"));

    // Journal : une ligne par export, sans identité, en ajout seul.
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_ecole_onde_export WHERE site_id = $1")
            .bind(s)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 6);
    assert!(
        sqlx::query("UPDATE ent_ecole_onde_export SET nb_lignes = 0 WHERE site_id = $1")
            .bind(s)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_ecole_onde_export WHERE site_id = $1")
            .bind(s)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}
