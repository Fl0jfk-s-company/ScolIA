//! Socle 41 (internat), lot I9a « Nuits du mois » : règles testées contre la base locale de test (feature `labo`) ;
//! sans `ENT_DATABASE_URL`, elles sont ignorées en local (échec explicite en CI).
//!
//! **Aucun test ne dépend de l'heure réelle** (règle 33) : chaque commande reçoit son instant (2 avril 2026, heure
//! d'été de Paris). Banc d'I2 : six garçons logés, sept nuits par semaine (mars 2026 : 31 nuits dues chacun).
//!
//! | Règle / cas | Test(s) |
//! |---|---|
//! | INT-233 (dues, servies, exceptionnelles ; une seule source : l'attendu ; idempotent ; versions en ajout seul) | `nuits_mois_calcul_idempotent_et_versions` |
//! | R-IT35 (causes regroupées, jamais exclusion ni santé ; quantités seulement) | `nuits_mois_causes_regroupees` |
//! | Mois en cours (veille), mois futur, droits, gardes SQL | `nuits_mois_gardes_et_droits` |

use super::tests_internat_i2::{banc, est_interdit, refus_de, utc, Banc, CPE};
use super::tests_internat_i3::PARENT;
use super::tests_internat_i4::PROF;
use chrono::NaiveDate;
use ent_types::internat_argent::*;
use uuid::Uuid;

fn mars() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, 1).unwrap()
}

fn calculer() -> NuitsMoisCalculerDto {
    NuitsMoisCalculerDto { mois: mars() }
}

async fn retrait(b: &Banc, eleve: Uuid, du: u32, au: u32, motif: &str) {
    sqlx::query(
        "INSERT INTO ent_internat_retrait (id, etablissement_id, eleve_id, du_nuit, au_nuit, motif_code, source, par_user_id) \
         VALUES ($1,$2,$3,$4,$5,$6,'cpe',$7)",
    )
    .bind(Uuid::new_v4())
    .bind(b.etab)
    .bind(eleve)
    .bind(NaiveDate::from_ymd_opt(2026, 3, du).unwrap())
    .bind(NaiveDate::from_ymd_opt(2026, 3, au).unwrap())
    .bind(motif)
    .bind(b.cpe)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
}

#[tokio::test]
async fn nuits_mois_calcul_idempotent_et_versions() {
    let Some(b) = banc().await else { return };
    let maintenant = utc(2026, 4, 2, 9, 0);
    let r = b
        .ent
        .calculer_nuits_mois_a(b.etab, b.cpe, CPE, &calculer(), maintenant)
        .await
        .unwrap();
    assert_eq!(r.jusqu_a, NaiveDate::from_ymd_opt(2026, 3, 31).unwrap());
    assert!(
        r.eleves >= 6 && r.nouvelles_versions == r.eleves && r.inchangees == 0,
        "{r:?}"
    );
    let v = b
        .ent
        .nuits_mois_a(b.etab, b.cpe, CPE, mars())
        .await
        .unwrap();
    let e = v.iter().find(|x| x.eleve_id == b.a[0]).unwrap();
    assert_eq!(
        (e.dues, e.servies, e.exceptionnelles, e.version),
        (31, 31, 0, 1)
    );
    assert!(e.non_servies.is_empty());
    assert_eq!(b.evenements("internat.nuits_mois").await.len(), 1);
    // Rejeu : rien ne change, rien n'est écrit, aucun nouvel événement.
    let r2 = b
        .ent
        .calculer_nuits_mois_a(b.etab, b.cpe, CPE, &calculer(), maintenant)
        .await
        .unwrap();
    assert_eq!((r2.nouvelles_versions, r2.inchangees), (0, r.eleves));
    assert_eq!(b.evenements("internat.nuits_mois").await.len(), 1);
    // Une valeur change : version suivante pour cet élève seulement, l'ancienne reste.
    retrait(&b, b.a[0], 10, 12, "fermeture").await;
    let r3 = b
        .ent
        .calculer_nuits_mois_a(b.etab, b.cpe, CPE, &calculer(), maintenant)
        .await
        .unwrap();
    assert_eq!(r3.nouvelles_versions, 1);
    let v = b
        .ent
        .nuits_mois_a(b.etab, b.cpe, CPE, mars())
        .await
        .unwrap();
    let e = v.iter().find(|x| x.eleve_id == b.a[0]).unwrap();
    assert_eq!((e.dues, e.servies, e.version), (31, 28, 2));
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_internat_nuit_mois WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(b.etab)
    .bind(b.a[0])
    .fetch_one(b.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 2);
    // Nuit exceptionnelle d'un élève non attendu ce soir-là : comptée exceptionnelle, jamais due.
    sqlx::query("INSERT INTO ent_internat_nuit_exceptionnelle (id, etablissement_id, eleve_id, nuit, motif_code, par_user_id) VALUES ($1,$2,$3,'2026-03-11','autre',$4)")
        .bind(Uuid::new_v4())
        .bind(b.etab)
        .bind(b.a[0])
        .bind(b.cpe)
        .execute(b.ent.pool_verif())
        .await
        .unwrap();
    // Le rythme couvre déjà cette nuit (retirée par la fermeture) : elle reste due et non servie.
    b.ent
        .calculer_nuits_mois_a(b.etab, b.cpe, CPE, &calculer(), maintenant)
        .await
        .unwrap();
    let v = b
        .ent
        .nuits_mois_a(b.etab, b.cpe, CPE, mars())
        .await
        .unwrap();
    let e = v.iter().find(|x| x.eleve_id == b.a[0]).unwrap();
    assert_eq!((e.dues, e.servies), (31, 28));
    // Des nuits qui disparaissent (séjour retiré) donnent une version à zéro, jamais une valeur périmée.
    sqlx::query(
        "UPDATE ent_eleve SET date_sortie = '2026-02-01' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(b.etab)
    .bind(b.a[1])
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    b.ent
        .calculer_nuits_mois_a(b.etab, b.cpe, CPE, &calculer(), maintenant)
        .await
        .unwrap();
    let v = b
        .ent
        .nuits_mois_a(b.etab, b.cpe, CPE, mars())
        .await
        .unwrap();
    let e = v.iter().find(|x| x.eleve_id == b.a[1]).unwrap();
    assert_eq!((e.dues, e.servies, e.version), (0, 0, 2));
}

#[tokio::test]
async fn nuits_mois_causes_regroupees() {
    let Some(b) = banc().await else { return };
    let maintenant = utc(2026, 4, 2, 9, 0);
    retrait(&b, b.a[0], 2, 4, "sante").await;
    retrait(&b, b.a[1], 5, 5, "exclusion_internat").await;
    retrait(&b, b.a[2], 8, 9, "sortie").await;
    retrait(&b, b.a[3], 15, 17, "mobilite").await;
    b.ent
        .calculer_nuits_mois_a(b.etab, b.cpe, CPE, &calculer(), maintenant)
        .await
        .unwrap();
    let v = b
        .ent
        .nuits_mois_a(b.etab, b.cpe, CPE, mars())
        .await
        .unwrap();
    let cause = |eleve: Uuid| {
        let e = v.iter().find(|x| x.eleve_id == eleve).unwrap();
        (
            e.dues,
            e.servies,
            e.non_servies
                .iter()
                .map(|c| (c.cause.clone(), c.nombre))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        cause(b.a[0]),
        (31, 28, vec![("decision_etablissement".into(), 3)])
    );
    assert_eq!(
        cause(b.a[1]),
        (31, 30, vec![("decision_etablissement".into(), 1)])
    );
    assert_eq!(cause(b.a[2]), (31, 29, vec![("absence_famille".into(), 2)]));
    assert_eq!(cause(b.a[3]), (31, 28, vec![("stage".into(), 3)]));
    // Jamais le motif : ni « sante » ni « exclusion » dans ce que lit la facturation.
    let json = serde_json::to_string(&v).unwrap();
    assert!(
        !json.contains("sante") && !json.contains("exclusion"),
        "{json}"
    );
}

#[tokio::test]
async fn nuits_mois_gardes_et_droits() {
    let Some(b) = banc().await else { return };
    let maintenant = utc(2026, 4, 2, 9, 0);
    let r = b
        .ent
        .calculer_nuits_mois_a(
            b.etab,
            b.cpe,
            CPE,
            &NuitsMoisCalculerDto {
                mois: NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(),
            },
            maintenant,
        )
        .await
        .unwrap();
    assert_eq!(
        r.jusqu_a,
        NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(),
        "le mois en cours s'arrête à la veille"
    );
    let r = b
        .ent
        .calculer_nuits_mois_a(
            b.etab,
            b.cpe,
            CPE,
            &NuitsMoisCalculerDto {
                mois: NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(),
            },
            maintenant,
        )
        .await;
    assert!(refus_de(&r, "aucune nuit passée"));
    let r = b
        .ent
        .calculer_nuits_mois_a(
            b.etab,
            b.cpe,
            CPE,
            &NuitsMoisCalculerDto {
                mois: NaiveDate::from_ymd_opt(2026, 3, 5).unwrap(),
            },
            maintenant,
        )
        .await;
    assert!(refus_de(&r, "premier jour"));
    assert!(est_interdit(
        &b.ent
            .calculer_nuits_mois_a(b.etab, b.prof, PROF, &calculer(), maintenant)
            .await
    ));
    assert!(est_interdit(
        &b.ent.nuits_mois_a(b.etab, b.prof, PROF, mars()).await
    ));
    assert!(est_interdit(
        &b.ent
            .nuits_mois_a(b.etab, b.cast.parent_lea.user_id, PARENT, mars())
            .await
    ));
    b.ent
        .calculer_nuits_mois_a(b.etab, b.cpe, CPE, &calculer(), maintenant)
        .await
        .unwrap();
    for sql in [
        "UPDATE ent_internat_nuit_mois SET dues = 1 WHERE etablissement_id = $1",
        "DELETE FROM ent_internat_nuit_mois WHERE etablissement_id = $1",
    ] {
        assert!(
            sqlx::query(sql)
                .bind(b.etab)
                .execute(b.ent.pool_verif())
                .await
                .is_err(),
            "{sql}"
        );
    }
}

#[tokio::test]
async fn exclu_de_l_internat_retire_de_la_liste_de_la_nuit() {
    let Some(b) = banc().await else { return };
    let nuit = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
    let poser = |eleve: Uuid, etat: &'static str, service: Option<&'static str>| {
        sqlx::query(
            "INSERT INTO ent_dis_etat_attendu (id, etablissement_id, eleve_id, source_type, source_id, etat, service, debut, fin) \
             VALUES ($1,$2,$3,'sanction',$4,$5,$6,$7,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(b.etab)
        .bind(eleve)
        .bind(Uuid::new_v4())
        .bind(etat)
        .bind(service)
        .bind(nuit)
        .execute(b.ent.pool_verif())
    };
    poser(b.a[0], "exclu_etablissement", None).await.unwrap();
    poser(b.a[1], "exclu_service", Some("internat"))
        .await
        .unwrap();
    // La demi-pension et la classe ne touchent pas la nuit.
    poser(b.a[2], "exclu_service", Some("demi_pension"))
        .await
        .unwrap();
    poser(b.a[3], "exclu_classe", None).await.unwrap();
    let lignes: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT eleve_id, statut, motif_code FROM ent_internat_attendu_calcule($1, $2)",
    )
    .bind(b.etab)
    .bind(nuit)
    .fetch_all(b.ent.pool_verif())
    .await
    .unwrap();
    let de = |e: Uuid| {
        lignes
            .iter()
            .find(|l| l.0 == e)
            .map(|l| (l.1.as_str(), l.2.as_deref()))
            .unwrap()
    };
    assert_eq!(de(b.a[0]), ("retire", Some("exclusion_internat")));
    assert_eq!(de(b.a[1]), ("retire", Some("exclusion_internat")));
    assert_eq!(de(b.a[2]).0, "attendu");
    assert_eq!(de(b.a[3]).0, "attendu");
}
