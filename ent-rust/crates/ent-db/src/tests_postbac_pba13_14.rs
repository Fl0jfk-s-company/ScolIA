//! Socle 51, lots PBA13 (indicateurs) et PBA14 (reprise).

use super::*;
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate};

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn siret_valide() -> String {
    loop {
        let n = uuid::Uuid::new_v4().as_u128() % 10_000_000_000_000;
        for d in 0..10 {
            let s = format!("{n:013}{d}");
            if domain_eleve::siret_cle_valide(&s) {
                return s;
            }
        }
    }
}

#[tokio::test]
async fn indicateurs_calcules_et_publies() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let coo = cast.direction.user_id;
    donner(&ent, etab, coo, &["apprentissage.contrats"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    assert!(matches!(
        ent.indicateurs_calcules(etab, cast.parent_lea.user_id, "parent", jour)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let i = ent
        .indicateurs_calcules(etab, coo, "direction", jour)
        .await
        .unwrap();
    assert!(i.jours_absents <= i.jours_centre_attendus);
    assert_eq!(indicateurs_sans_jour(&i), (i.jours_centre_attendus == 0));

    assert!(
        ent.indicateur_publie_enregistrer(
            etab,
            coo,
            "direction",
            "inserjeunes_emploi",
            "Emploi à 6 mois",
            "142",
            "pourcentage",
            "2025",
            "https://exemple.test/ij",
            jour
        )
        .await
        .is_err(),
        "pourcentage > 100"
    );
    assert!(
        ent.indicateur_publie_enregistrer(
            etab,
            coo,
            "direction",
            "inserjeunes_emploi",
            "Emploi à 6 mois",
            "72.5",
            "pourcentage",
            "2025",
            "http://exemple.test/ij",
            jour
        )
        .await
        .is_err(),
        "source non https"
    );
    ent.indicateur_publie_enregistrer(
        etab,
        coo,
        "direction",
        "inserjeunes_emploi",
        "Emploi à 6 mois",
        "72.5",
        "pourcentage",
        "2025",
        "https://exemple.test/ij",
        jour - Duration::days(30),
    )
    .await
    .unwrap();
    ent.indicateur_publie_enregistrer(
        etab,
        coo,
        "direction",
        "inserjeunes_emploi",
        "Emploi à 6 mois",
        "74.0",
        "pourcentage",
        "2025",
        "https://exemple.test/ij",
        jour,
    )
    .await
    .unwrap();
    let p = ent
        .indicateurs_publies(etab, coo, "direction")
        .await
        .unwrap();
    let ij = p.iter().find(|x| x.code == "inserjeunes_emploi").unwrap();
    assert_eq!(
        ij.valeur.to_string(),
        "74.00",
        "dernière publication affichée telle quelle"
    );
    assert!(
        sqlx::query(
            "UPDATE ent_indicateur_publie SET valeur = 99 WHERE code = 'inserjeunes_emploi'"
        )
        .execute(ent.pool_verif())
        .await
        .is_err(),
        "ajout seul"
    );
}

fn indicateurs_sans_jour(i: &crate::postbac_pba13_14::IndicateursCalcules) -> bool {
    i.taux_presence_centre().is_none()
}

#[tokio::test]
async fn reprise_en_propositions_sans_doublon_et_purge() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let coo = cast.direction.user_id;
    donner(&ent, etab, coo, &["interop.cfa"]).await;
    let ech = ent
        .echange_cfa_declarer(
            etab,
            coo,
            "direction",
            "CFA reprise",
            "csv",
            "a_la_demande",
            &["dates_contrat".into()],
        )
        .await
        .unwrap();
    let siret = siret_valide();
    let uniq = uuid::Uuid::new_v4().simple().to_string();
    let l = |n: i32, c: &str, v: &str| (n, c.to_string(), v.to_string());
    let lot = vec![
        l(1, "reference", &format!("R-{uniq}-1")),
        l(1, "siret", &siret),
        l(1, "diplome", "BTS-SIO"),
        l(1, "debut", "2026-09-01"),
        l(1, "fin", "2027-08-31"),
        l(2, "reference", &format!("R-{uniq}-2")),
        l(2, "siret", "12345678901234"),
        l(2, "diplome", "BTS-SIO"),
        l(2, "debut", "2026-09-01"),
        l(2, "fin", "2027-08-31"),
        l(3, "reference", &format!("R-{uniq}-3")),
        l(3, "siret", &siret),
        l(3, "diplome", "BTS-SIO"),
        l(3, "debut", "2026-09-01"),
        l(3, "fin", "pas une date"),
    ];
    assert!(matches!(
        ent.reprise_deposer(etab, cast.parent_lea.user_id, "parent", "x", &lot)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .reprise_deposer(
            etab,
            coo,
            "direction",
            "x",
            &[l(1, "colonne_inconnue", "v")]
        )
        .await
        .is_err());
    let id = ent
        .reprise_deposer(etab, coo, "direction", "Export CFA 2026", &lot)
        .await
        .unwrap();
    assert!(
        ent.reprise_deposer(etab, coo, "direction", "Export CFA 2026 bis", &lot)
            .await
            .is_err(),
        "lot identique déjà déposé"
    );
    let (avant,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_apprentissage_contrat WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let b = ent
        .reprise_vers_import(etab, coo, "direction", id, ech)
        .await
        .unwrap();
    assert_eq!(b.reprises, 1);
    assert_eq!(
        b.rejetees.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
        vec![2, 3]
    );
    let (apres,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_apprentissage_contrat WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avant, apres, "la reprise ne crée aucun contrat");
    let lignes = ent
        .import_cfa_lignes(etab, coo, "direction", b.import_id.unwrap())
        .await
        .unwrap();
    assert_eq!(lignes.len(), 1);
    assert_eq!(lignes[0].statut, "proposee");
    assert!(
        ent.reprise_vers_import(etab, coo, "direction", id, ech)
            .await
            .is_err(),
        "rejouer ne duplique pas"
    );

    // Purge à 60 jours : un lot récent reste, un lot ancien disparaît avec ses lignes.
    assert_eq!(
        ent.reprise_purger(
            etab,
            coo,
            "direction",
            NaiveDate::from_ymd_opt(2000, 1, 1).unwrap()
        )
        .await
        .unwrap(),
        0
    );
    sqlx::query("UPDATE ent_apprentissage_reprise_lot SET depose_le = now() - interval '61 days' WHERE id = $1").bind(id).execute(ent.pool_verif()).await.unwrap();
    assert_eq!(
        ent.reprise_purger(etab, coo, "direction", domain_eleve::horloge::jour_paris())
            .await
            .unwrap(),
        1
    );
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_apprentissage_reprise_ligne WHERE lot_id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 0);
}
