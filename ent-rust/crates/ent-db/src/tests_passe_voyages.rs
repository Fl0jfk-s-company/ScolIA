//! Passe de sécurité du 25 décembre 2026 (voyages). Sous-module de `tests_voyages_v1` (cadre : sortie
//! facultative, campagne ouverte, titulaires). Sans `ENT_DATABASE_URL` : les tests avec base sont ignorés.

use super::*;

#[tokio::test]
async fn signer_ne_revele_pas_le_refus_de_l_autre_titulaire() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Porto").await;
    c.campagne(s.id, false, false).await;
    let (pere_user, _) = c.titulaire_de(c.eleves[0]).await;
    c.ent
        .voyage_engagement_envoyer(&c.prof_a(), s.id, true)
        .await
        .unwrap();
    let p0 = c.participant(s.id, c.eleves[0]).await;
    let pere = c.a(pere_user, Role::Parent);
    assert_eq!(
        c.ent
            .voyage_engagement_signer(&pere, s.id, p0, "refuse", None)
            .await
            .unwrap(),
        "refusee"
    );
    let mere = c.a(c.parent, Role::Parent);
    let prix = c
        .ent
        .voyage_engagement_lire(&mere, s.id, p0)
        .await
        .unwrap()
        .prix_centimes;
    assert_eq!(
        c.ent
            .voyage_engagement_signer(&mere, s.id, p0, "accepte", prix)
            .await
            .unwrap(),
        "attendue"
    );
}

#[tokio::test]
async fn accord_papier_apres_refus_en_ligne_exige_le_scan_et_previent_le_parent() {
    let Some(c) = cadre().await else { return };
    let s = c.facultative("Voyage Turin").await;
    c.campagne(s.id, false, false).await;
    c.ent
        .voyage_engagement_envoyer(&c.prof_a(), s.id, true)
        .await
        .unwrap();
    let p0 = c.participant(s.id, c.eleves[0]).await;
    let mere = c.personne(c.parent).await;
    c.ent
        .voyage_engagement_signer(&c.a(c.parent, Role::Parent), s.id, p0, "refuse", None)
        .await
        .unwrap();
    let mut g = c.guichet(p0, "autorisation_participation", "accepte", mere);
    g.signee_le = c.jour - Duration::days(3);
    assert!(est_refus(
        &c.ent
            .voyage_autorisation_guichet(&c.prof_a(), s.id, g.clone())
            .await
            .unwrap_err()
    ));
    g.scan = Some(ScanSaisie {
        nom: "coupon.pdf".into(),
        mime: None,
        contenu: pdf("accord"),
    });
    c.ent
        .voyage_autorisation_guichet(&c.prof_a(), s.id, g)
        .await
        .unwrap();
    let avis: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'voyages.autorisation_papier'")
        .bind(c.parent)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(avis, 1);
}

#[test]
fn l_extrait_ne_rend_pas_l_etat_du_participant() {
    for (table, colonnes) in [
        ("ent_sortie_participant", &["etat"][..]),
        (
            "ent_sortie_participant_fait",
            &["etat_avant", "etat_apres"][..],
        ),
    ] {
        let classe = crate::registre_donnees::REGISTRE
            .iter()
            .find(|t| t.nom == table)
            .expect("table");
        assert_eq!(classe.colonnes_hors_export, colonnes, "{table}");
    }
}
