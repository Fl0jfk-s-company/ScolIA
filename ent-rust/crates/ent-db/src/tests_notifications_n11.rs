//! Socle 8, lot N11 (finance) : l'avis de facture passe par la brique de notification, une seule fois, aux seuls
//! payeurs du foyer.

use crate::tests_formulaires_fo0::labo;
use uuid::Uuid;

#[tokio::test]
async fn avis_de_facture_par_la_brique_une_seule_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (facture, foyer) = (Uuid::new_v4(), cast.foyer_tom_id);
    let payeurs = ent.foyers.payeurs_foyer_joignables(etab, foyer).await.unwrap();
    assert!(payeurs.iter().any(|p| p.2), "le foyer de Tom a un payeur membre");
    let n = ent
        .notify_payeurs_foyer_mail(
            etab,
            foyer,
            cast.eleve_tom_id,
            "facture",
            "Facture N11",
            "Votre facture N11 est disponible.",
            "facture",
            facture,
            Some(cast.compta.user_id),
            Vec::new(),
        )
        .await
        .unwrap();
    assert!(n >= 1);
    let envois = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_notification_envoi WHERE etablissement_id = $1 AND source_id = $2",
        )
        .bind(etab)
        .bind(facture)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    let (premiers, directs): (i64, i64) = (
        envois().await,
        sqlx::query_scalar("SELECT count(*) FROM ent_mail_outbox WHERE etablissement_id = $1 AND source_id = $2")
            .bind(etab)
            .bind(facture)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap(),
    );
    assert!(premiers >= 1, "aucun envoi planifié : l'avis serait perdu");
    assert_eq!(directs, 0, "pas de second courriel direct");
    ent.notify_payeurs_foyer_mail(
        etab,
        foyer,
        cast.eleve_tom_id,
        "facture",
        "Facture N11",
        "Votre facture N11 est disponible.",
        "facture",
        facture,
        Some(cast.compta.user_id),
        Vec::new(),
    )
    .await
    .unwrap();
    assert_eq!(envois().await, premiers, "pas de doublon");
}
