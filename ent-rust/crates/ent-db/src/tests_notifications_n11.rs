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

/// Même règle que le courriel sur le nouveau moteur : un payeur interdit de communication ne reçoit rien, quittance et
/// pré-notification comprises, et la comptabilité est prévenue sans le motif. Foyer et élève neufs : rien de partagé.
#[tokio::test]
async fn payeur_interdit_de_communication_rien_ne_part_et_la_compta_le_sait() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, parent) = (cast.etablissement_id, cast.parent_lea.user_id);
    let jour = domain_eleve::horloge::jour_paris() + chrono::Duration::days(30);
    let f = crate::tests_paiements_p3::famille(&ent, &cast, parent, &[(1, 1000, jour)]).await;
    let foyer = f.foyer;
    let eleve: Uuid = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND foyer_id = $2")
        .bind(etab)
        .bind(foyer)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let pour_le_parent = |source: Uuid| {
        let ent = &ent;
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT (SELECT count(*) FROM ent_notification_envoi
                          WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND source_id = $3)
                      + (SELECT count(*) FROM ent_mail_outbox m JOIN ent_user u ON u.email = m.to_email
                          WHERE m.etablissement_id = $1 AND u.id = $2 AND m.source_id = $3)",
            )
            .bind(etab)
            .bind(parent)
            .bind(source)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
        }
    };
    let envoyer = |kind: &'static str, source: Uuid, piece: bool| {
        let ent = &ent;
        let compta = cast.compta.user_id;
        async move {
            let pieces = if piece {
                vec![ent_mail::MailAttachment { filename: "q.pdf".into(), mime: "application/pdf".into(), bytes: vec![1] }]
            } else {
                Vec::new()
            };
            ent.notify_payeurs_foyer_mail(etab, foyer, eleve, kind, "Avis N11", "Texte neutre.", "facture", source, Some(compta), pieces)
                .await
                .unwrap();
        }
    };
    let nouveau_moteur = |evenement: Uuid| {
        let ent = &ent;
        async move {
            let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
            let n = crate::finances::notifier_payeurs(&mut tx, etab, foyer, evenement, "fin.facture", "Nouvelle facture", "Texte neutre.")
                .await
                .unwrap();
            tx.commit().await.unwrap();
            n
        }
    };

    let lot = || async {
        let b = ent_types::finances::PreparationBody { date_execution: jour };
        ent.apercu_prelevements_for_actor(etab, cast.compta.user_id, "compta", &b).await.unwrap()
    };
    assert!(lot().await.lignes.iter().any(|l| l.foyer_id == foyer), "payeur normal : prélevable");

    // Payeur normal : les deux moteurs le préviennent.
    let normal = Uuid::new_v4();
    envoyer("facture", normal, false).await;
    assert!(pour_le_parent(normal).await >= 1);
    assert_eq!(nouveau_moteur(Uuid::new_v4()).await, 1);

    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du,
                                             decide_par)
         SELECT $1, $2, l.eleve_id, l.personne_id, ARRAY['communication'], 'ordonnance_protection', 'aucune communication',
                ent_aujourdhui_etab($2), $4
           FROM ent_eleve_lien l WHERE l.etablissement_id = $2 AND l.eleve_id = $3 AND l.user_id = $5",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(cast.direction.user_id)
    .bind(parent)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    for (kind, piece) in [("facture", false), ("quittance", true), ("paiements.prenotification", false)] {
        let source = Uuid::new_v4();
        envoyer(kind, source, piece).await;
        assert_eq!(pour_le_parent(source).await, 0, "{kind}");
    }
    assert_eq!(nouveau_moteur(Uuid::new_v4()).await, 0);
    // Personne à qui remettre la pré-notification : le foyer est écarté du lot, pas prélevé.
    let apres = lot().await;
    assert!(!apres.lignes.iter().any(|l| l.foyer_id == foyer), "prélevé sans pré-notification");
    assert!(apres.ecartes.iter().any(|e| e.foyer_id == foyer));
    let (signales, motif): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE corps ILIKE '%ordonnance%' OR corps ILIKE '%interdi%')
           FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'fin.avis_non_envoye'
            AND corps LIKE '%Foyer P3%'",
    )
    .bind(etab)
    .bind(cast.compta.user_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(signales >= 4, "signalés : {signales}");
    assert_eq!(motif, 0, "jamais le motif");
}

/// L'autre parent est prévenu d'un départ même s'il a choisi le seul SMS pour ce sujet : seuls l'heure et les autres canaux se règlent.
#[tokio::test]
async fn avis_de_depart_impossible_a_couper() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, parent) = (cast.etablissement_id, cast.parent_lea.user_id);
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_preference_notification_ligne (etablissement_id, user_id, ligne, canal_email, canal_sms, canal_push, resume)
         VALUES ($1, $2, 'argent', false, true, false, 'immediat')
         ON CONFLICT (etablissement_id, user_id, ligne) DO UPDATE SET canal_email = false, canal_sms = true, canal_push = false",
    )
    .bind(etab)
    .bind(parent)
    .execute(&mut *tx)
    .await
    .unwrap();
    let (coupe, _) = crate::notification_reglages::pour_nature(&mut tx, etab, parent, "inscriptions.autre").await.unwrap();
    let (garde, _) = crate::notification_reglages::pour_nature(&mut tx, etab, parent, "inscriptions.depart").await.unwrap();
    assert!(!coupe.email, "un avis ordinaire suit la préférence");
    assert!(garde.email, "l'avis de départ ne se coupe pas");
    tx.rollback().await.unwrap();
}
