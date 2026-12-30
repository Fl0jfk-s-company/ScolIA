//! Messagerie, lot M11a (`docs/socles/16_MESSAGERIE.md` §15) : clôture au départ, lot d'élimination, export personnel.

use super::tests_messagerie_m1::{ouvrir_un, role};
use ent_auth::Role;

#[tokio::test]
async fn m11_depart_lot_visa_gel_et_export() {
    let Some((ent, cast)) = super::tests_messagerie_m1::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, lily, tom, harry) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
        cast.eleve_lea_id,
    );
    let a = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Conservation A").await;
    let b = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Conservation B").await;
    // Un message d'un autre parent : l'export de Lily ne doit pas le nommer.
    sqlx::query("INSERT INTO ent_msg (id, etablissement_id, fil_id, auteur_user_id, corps, created_at, type) VALUES ($1,$2,$3,$4,'bonjour',clock_timestamp(),'texte')")
        .bind(uuid::Uuid::new_v4()).bind(etab).bind(a.fil.id).bind(tom).execute(ent.pool()).await.unwrap();
    // Seule la direction clôt et propose.
    assert!(ent
        .clore_fils_eleve_sorti_for_actor(etab, cpe, role(Role::Cpe), harry)
        .await
        .is_err());
    assert!(ent
        .proposer_lot_elimination_for_actor(etab, cpe, role(Role::Cpe))
        .await
        .is_err());
    // Le fil B est gelé avant la clôture : il reste gelé.
    sqlx::query("UPDATE ent_msg_fil SET etat = 'gele' WHERE id = $1")
        .bind(b.fil.id)
        .execute(ent.pool())
        .await
        .unwrap();
    let n = ent
        .clore_fils_eleve_sorti_for_actor(etab, dir, role(Role::Direction), harry)
        .await
        .unwrap();
    assert!(n >= 1);
    let etat_b: String = sqlx::query_scalar("SELECT etat FROM ent_msg_fil WHERE id = $1")
        .bind(b.fil.id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(etat_b, "gele");
    // Pas encore échu : aucun lot pour A.
    let l0 = ent
        .proposer_lot_elimination_for_actor(etab, dir, role(Role::Direction))
        .await
        .unwrap();
    assert!(l0.lot_id.is_none() || l0.nb_fils >= 0);
    let dans_lot0: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_msg_purge_lot_fil WHERE fil_id = $1")
            .bind(a.fil.id)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert_eq!(dans_lot0, 0, "durée non échue");
    // Échéance dépassée : A entre dans le lot, B (gelé, puis clos de force) n'y entre jamais tant qu'il est gelé.
    sqlx::query("UPDATE ent_msg_fil SET clos_le = now() - interval '4 months' WHERE id = $1")
        .bind(a.fil.id)
        .execute(ent.pool())
        .await
        .unwrap();
    let l = ent
        .proposer_lot_elimination_for_actor(etab, dir, role(Role::Direction))
        .await
        .unwrap();
    let lot = l.lot_id.expect("lot");
    let (a_dans, b_dans): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE fil_id = $2), count(*) FILTER (WHERE fil_id = $3) FROM ent_msg_purge_lot_fil WHERE lot_id = $1")
        .bind(lot).bind(a.fil.id).bind(b.fil.id).fetch_one(ent.pool()).await.unwrap();
    assert_eq!((a_dans, b_dans), (1, 0));
    // Pas de second lot pour le même fil ; visa refusé à la CPE et sans référence ; le gel postérieur retire le fil.
    let l2 = ent
        .proposer_lot_elimination_for_actor(etab, dir, role(Role::Direction))
        .await
        .unwrap();
    assert!(l2.lot_id.is_none());
    assert!(ent
        .viser_lot_elimination_for_actor(etab, cpe, role(Role::Cpe), lot, "AD-2026-001")
        .await
        .is_err());
    assert!(ent
        .viser_lot_elimination_for_actor(etab, dir, role(Role::Direction), lot, "  ")
        .await
        .is_err());
    sqlx::query("UPDATE ent_msg_fil SET etat = 'gele' WHERE id = $1")
        .bind(a.fil.id)
        .execute(ent.pool())
        .await
        .unwrap();
    let v = ent
        .viser_lot_elimination_for_actor(etab, dir, role(Role::Direction), lot, "AD-2026-001")
        .await
        .unwrap();
    assert_eq!(v.nb_fils, 0, "le gel prime : le lot vidé est annulé");
    let etat_lot: String = sqlx::query_scalar("SELECT etat FROM ent_msg_purge_lot WHERE id = $1")
        .bind(lot)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(etat_lot, "annule");
    // Un lot annulé ne se vise plus.
    assert!(ent
        .viser_lot_elimination_for_actor(etab, dir, role(Role::Direction), lot, "AD-2026-002")
        .await
        .is_err());
    // Visa nominal : levée du gel, nouveau lot, visa.
    sqlx::query("UPDATE ent_msg_fil SET etat = 'clos' WHERE id = $1")
        .bind(a.fil.id)
        .execute(ent.pool())
        .await
        .unwrap();
    let l3 = ent
        .proposer_lot_elimination_for_actor(etab, dir, role(Role::Direction))
        .await
        .unwrap();
    let v3 = ent
        .viser_lot_elimination_for_actor(
            etab,
            dir,
            role(Role::Direction),
            l3.lot_id.unwrap(),
            "AD-2026-003",
        )
        .await
        .unwrap();
    assert_eq!(v3.nb_fils, 1);
    // Export de Lily : ses fils seulement, tiers masqués, aucun fil de la CPE seule.
    let ex = ent
        .exporter_mes_echanges_for_actor(etab, lily, role(Role::Parent))
        .await
        .unwrap();
    let fa = ex
        .fils
        .iter()
        .find(|f| f.fil_id == a.fil.id)
        .expect("fil A exporté");
    assert!(fa
        .messages
        .iter()
        .any(|m| m.auteur == "autre participant" && m.corps == "bonjour"));
    assert!(!fa.messages.iter().any(|m| m.auteur.contains("Tom")));
    let ex_tom_sans_fil = ent
        .exporter_mes_echanges_for_actor(etab, cast.eleve_tom_id, role(Role::Eleve))
        .await
        .unwrap();
    assert!(ex_tom_sans_fil.fils.iter().all(|f| f.fil_id != a.fil.id));
}

/// L'export suit le contrôle de lecture de l'écran : différé non remis, participation suspendue, lien suspendu.
#[tokio::test]
async fn m11_export_suit_la_lecture_de_l_ecran() {
    let Some((ent, cast)) = super::tests_messagerie_m1::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, harry) = (cast.cpe.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let a = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Export A")
        .await
        .fil
        .id;
    let b = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Export B")
        .await
        .fil
        .id;
    for (corps, remise) in [
        ("déjà remis", "- interval '1 second'"),
        ("remis demain", "+ interval '1 day'"),
    ] {
        sqlx::query(&format!(
            "INSERT INTO ent_msg (id, etablissement_id, fil_id, auteur_user_id, corps, created_at, type, remise_prevue_le)
             VALUES ($1,$2,$3,$4,$5,clock_timestamp(),'texte', now() {remise})"
        ))
        .bind(uuid::Uuid::new_v4())
        .bind(etab)
        .bind(a)
        .bind(cpe)
        .bind(corps)
        .execute(ent.pool())
        .await
        .unwrap();
    }
    // (fil, textes) de l'export d'un compte, réduit aux deux fils du test.
    let export = |user, r: Role| {
        let ent = &ent;
        async move {
            let e = ent
                .exporter_mes_echanges_for_actor(etab, user, role(r))
                .await
                .expect("export");
            e.fils
                .into_iter()
                .filter(|f| f.fil_id == a || f.fil_id == b)
                .map(|f| {
                    (
                        f.fil_id,
                        f.messages.into_iter().map(|m| m.corps).collect::<Vec<_>>(),
                    )
                })
                .collect::<std::collections::HashMap<_, _>>()
        }
    };
    // Témoin : les deux fils ; le message remis y est, le différé non (ni pour son auteur : il n'est pas échangé).
    let e = export(lily, Role::Parent).await;
    assert_eq!(e.len(), 2);
    assert_eq!(e[&a].len(), 2, "ouverture et message remis : {:?}", e[&a]);
    assert!(e[&a].iter().any(|c| c == "déjà remis"));
    let e = export(cpe, Role::Cpe).await;
    assert!(e[&a].iter().any(|c| c == "déjà remis") && !e[&a].iter().any(|c| c == "remis demain"));
    // Participation suspendue sur B : B sort de l'export.
    let n = sqlx::query(
        "UPDATE ent_msg_participant SET suspendu_le = now() WHERE fil_id = $1 AND cote = 'famille'",
    )
    .bind(b)
    .execute(ent.pool())
    .await
    .unwrap()
    .rows_affected();
    assert_eq!(n, 1);
    let e = export(lily, Role::Parent).await;
    assert!(e.contains_key(&a) && !e.contains_key(&b));
    // Lien suspendu : plus rien à l'écran, plus rien à l'export (la CPE garde le sien).
    let n = sqlx::query(
        "UPDATE ent_eleve_lien SET suspendu_le = now(), suspension_motif = 'mesure de test'
          WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(harry)
    .bind(lily)
    .execute(ent.pool())
    .await
    .unwrap()
    .rows_affected();
    assert_eq!(n, 1);
    assert!(
        !super::tests_messagerie_m1::lit(&ent, etab, lily, Role::Parent, a).await,
        "témoin : l'écran refuse"
    );
    assert!(
        export(lily, Role::Parent).await.is_empty(),
        "lien suspendu : rien n'est exporté"
    );
    assert!(export(cpe, Role::Cpe).await.contains_key(&a));
}
