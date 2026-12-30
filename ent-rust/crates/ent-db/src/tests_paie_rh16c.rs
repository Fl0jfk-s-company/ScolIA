//! Socle 49 (paie), lot RH16c : la direction consulte un bulletin individuel, sur motif journalisé (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | sans droit, rien : ni liste ni consultation | `sans_droit_rien` |
//! | motif obligatoire, bornes ; consultation journalisée avec le motif ; liste sans montant | `motif_et_journal` |
//! | jamais pour sa propre paie, ni calcul non validé, ni inconnu : « introuvable » | `jamais_pour_soi_ni_non_valide` |
//! | jamais en masse : plafond par heure glissante | `jamais_en_masse` |
//! | le salarié voit qui a consulté son bulletin ; pas celui d'un autre ; le journal est en ajout seul | `le_salarie_voit_les_consultations` |

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh16::{annee_neuve, banc, bulletin};
use crate::tests_paie_rh2::droits_contrat;
use uuid::Uuid;

const MOTIF: &str = "Vérification demandée par le salarié";

#[tokio::test]
async fn sans_droit_rien() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let a = annee_neuve();
    let id = bulletin(&ent, &b, a, 11, true, b.autre, b.contrat_autre, 150_000).await;
    interdit(
        ent.paie_bulletins_du_salarie_a(b.c.etab, b.c.valid, COMPTA, b.autre)
            .await,
    );
    interdit(
        ent.paie_consulter_bulletin_a(b.c.etab, b.c.valid, COMPTA, id, MOTIF, t(9, 9))
            .await,
    );
}

#[tokio::test]
async fn motif_et_journal() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, b.c.etab, b.c.valid, &["paie.bulletins.lire"]).await;
    let a = annee_neuve();
    let nov = bulletin(&ent, &b, a, 11, true, b.autre, b.contrat_autre, 150_000).await;
    let dec = bulletin(&ent, &b, a, 12, true, b.autre, b.contrat_autre, 152_000).await;
    let brouillon = bulletin(&ent, &b, a + 1, 1, false, b.autre, b.contrat_autre, 1).await;
    let l = ent
        .paie_bulletins_du_salarie_a(b.c.etab, b.c.valid, COMPTA, b.autre)
        .await
        .unwrap();
    let ids: Vec<Uuid> = l.iter().filter(|x| x.annee == a).map(|x| x.id).collect();
    assert_eq!(ids, vec![dec, nov]);
    assert!(!l.iter().any(|x| x.id == brouillon));
    // Motif absent, vide, trop court, trop long : refus, et rien n'est journalisé.
    for motif in ["", "   ", "court", &"x".repeat(501)] {
        invalide(
            ent.paie_consulter_bulletin_a(b.c.etab, b.c.valid, COMPTA, dec, motif, t(9, 9))
                .await,
        );
    }
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_paie_bulletin_consultation WHERE etablissement_id = $1 AND bulletin_id = $2",
    )
    .bind(b.c.etab)
    .bind(dec)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0);
    let d = ent
        .paie_consulter_bulletin_a(b.c.etab, b.c.valid, COMPTA, dec, MOTIF, t(9, 10))
        .await
        .unwrap();
    assert_eq!(d.resume.id, dec);
    assert_eq!(d.brut_centimes, 200_000);
    assert!(!d.lignes.iter().any(|l| l.rubrique == "prelevement_source"));
    let (qui, motif): (Uuid, String) = sqlx::query_as(
        "SELECT consulte_par_user_id, motif FROM ent_paie_bulletin_consultation WHERE etablissement_id = $1 AND bulletin_id = $2",
    )
    .bind(b.c.etab)
    .bind(dec)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(qui, b.c.valid);
    assert_eq!(motif, MOTIF);
}

#[tokio::test]
async fn jamais_pour_soi_ni_non_valide() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    // Le salarié `moi` (le professeur) reçoit le droit : il ne lit pas sa propre paie par cette voie.
    donner(&ent, b.c.etab, cast.prof.user_id, &["paie.bulletins.lire"]).await;
    donner(&ent, b.c.etab, b.c.valid, &["paie.bulletins.lire"]).await;
    let a = annee_neuve();
    let mien = bulletin(&ent, &b, a, 11, true, b.moi, b.contrat_moi, 150_000).await;
    let brouillon = bulletin(&ent, &b, a + 1, 1, false, b.autre, b.contrat_autre, 1).await;
    assert!(ent
        .paie_consulter_bulletin_a(
            b.c.etab,
            cast.prof.user_id,
            "enseignant",
            mien,
            MOTIF,
            t(9, 9)
        )
        .await
        .is_err());
    assert!(ent
        .paie_bulletins_du_salarie_a(b.c.etab, cast.prof.user_id, "enseignant", b.moi)
        .await
        .is_err());
    for id in [brouillon, Uuid::new_v4()] {
        assert!(ent
            .paie_consulter_bulletin_a(b.c.etab, b.c.valid, COMPTA, id, MOTIF, t(9, 9))
            .await
            .is_err());
    }
}

#[tokio::test]
async fn jamais_en_masse() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    donner(&ent, b.c.etab, b.c.valid, &["paie.bulletins.lire"]).await;
    let a = annee_neuve();
    let id = bulletin(&ent, &b, a, 11, true, b.autre, b.contrat_autre, 150_000).await;
    for i in 0..crate::paie_rh16c::MAX_CONSULTATIONS_PAR_HEURE {
        ent.paie_consulter_bulletin_a(
            b.c.etab,
            b.c.valid,
            COMPTA,
            id,
            MOTIF,
            t(9, 9) + chrono::Duration::seconds(i),
        )
        .await
        .unwrap();
    }
    invalide(
        ent.paie_consulter_bulletin_a(
            b.c.etab,
            b.c.valid,
            COMPTA,
            id,
            MOTIF,
            t(9, 9) + chrono::Duration::minutes(30),
        )
        .await,
    );
    // Une heure plus tard, la fenêtre glissante s'est vidée.
    ent.paie_consulter_bulletin_a(
        b.c.etab,
        b.c.valid,
        COMPTA,
        id,
        MOTIF,
        t(9, 9) + chrono::Duration::minutes(75),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn le_salarie_voit_les_consultations() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    donner(&ent, b.c.etab, b.c.valid, &["paie.bulletins.lire"]).await;
    let a = annee_neuve();
    let mien = bulletin(&ent, &b, a, 11, true, b.moi, b.contrat_moi, 150_000).await;
    let autrui = bulletin(&ent, &b, a, 10, true, b.autre, b.contrat_autre, 150_000).await;
    ent.paie_consulter_bulletin_a(b.c.etab, b.c.valid, COMPTA, mien, MOTIF, t(9, 9))
        .await
        .unwrap();
    ent.paie_consulter_bulletin_a(b.c.etab, b.c.valid, COMPTA, autrui, MOTIF, t(9, 9))
        .await
        .unwrap();
    let vues = ent
        .rh_consultations_de_mes_bulletins_a(b.c.etab, cast.prof.user_id)
        .await
        .unwrap();
    assert!(vues
        .iter()
        .any(|v| v.bulletin_id == mien && v.motif == MOTIF));
    assert!(!vues.iter().any(|v| v.bulletin_id == autrui));
    // Un non-salarié n'a rien à voir.
    assert!(ent
        .rh_consultations_de_mes_bulletins_a(b.c.etab, b.c.valid)
        .await
        .is_err());
    // Ajout seul : ni modification ni suppression, même avec un accès direct.
    assert!(sqlx::query(
        "UPDATE ent_paie_bulletin_consultation SET motif = 'effacé effacé' WHERE bulletin_id = $1"
    )
    .bind(mien)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_paie_bulletin_consultation WHERE bulletin_id = $1")
            .bind(mien)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}
