//! Socle 36, lot SO3 (préoccupations entrantes). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::{agent, labo};
use uuid::Uuid;

/// Cellule : direction (titulaire), administratif (délégué), CPE (membre) ; le prof signale seulement.
pub(crate) async fn preparer(ent: &PgEnt, cast: &LaboCast) {
    let etab = cast.etablissement_id;
    let cellule = [
        "suivi.cellule_protection.gerer",
        "suivi.ip.lire",
        "suivi.ip.rediger",
        "suivi.preoccupation.traiter",
    ];
    for u in [
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
    ] {
        donner(ent, etab, u, &cellule).await;
    }
    donner(
        ent,
        etab,
        cast.prof.user_id,
        &["suivi.preoccupation.signaler"],
    )
    .await;
    let dir = cast.direction.user_id;
    let a_chef = agent(ent, etab, dir).await;
    let a_del = agent(ent, etab, cast.administratif.user_id).await;
    let a_cpe = agent(ent, etab, cast.cpe.user_id).await;
    ent.suivi_cercle_ajouter(etab, dir, "direction", "protection", a_chef, "titulaire")
        .await
        .unwrap();
    ent.suivi_cercle_ajouter(etab, dir, "direction", "protection", a_del, "delegue")
        .await
        .unwrap();
    ent.suivi_cercle_ajouter(etab, dir, "direction", "protection", a_cpe, "membre")
        .await
        .unwrap();
}

#[tokio::test]
async fn l_emetteur_ne_voit_que_le_statut_et_le_destinataire_prend_et_oriente() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    preparer(&ent, &cast).await;
    let (prof, cpe) = (cast.prof.user_id, cast.cpe.user_id);
    let pre = ent
        .preoccupation_signaler(
            etab,
            prof,
            "prof",
            cast.eleve_lea_id,
            "direct",
            None,
            "protection",
            None,
            false,
            "Elle a dit : « je ne veux plus rentrer ».",
        )
        .await
        .unwrap();
    // L'émetteur voit un statut, jamais le texte ni l'orientation.
    let st = ent
        .preoccupations_mes_statuts(etab, prof, "prof")
        .await
        .unwrap();
    assert_eq!(st.len(), 1);
    assert!(st[0].prise_en_compte_le.is_none());
    assert!(ent
        .preoccupations_file(etab, prof, "prof", true)
        .await
        .is_err());
    assert!(ent
        .preoccupation_lire(etab, prof, "prof", pre)
        .await
        .is_err());
    // Le destinataire lit, prend, oriente vers une information préoccupante : un dossier s'ouvre avec le texte en version 1.
    let d = ent.preoccupation_lire(etab, cpe, "cpe", pre).await.unwrap();
    assert!(d.texte.contains("je ne veux plus rentrer"));
    ent.preoccupation_prendre(etab, cpe, "cpe", pre)
        .await
        .unwrap();
    assert!(
        ent.preoccupation_prendre(etab, cpe, "cpe", pre)
            .await
            .is_err(),
        "prise une seule fois"
    );
    let st = ent
        .preoccupations_mes_statuts(etab, prof, "prof")
        .await
        .unwrap();
    assert!(st[0].prise_en_compte_le.is_some());
    let dossier = ent
        .preoccupation_orienter(etab, cpe, "cpe", pre, "ip", None)
        .await
        .unwrap();
    assert!(dossier.is_some());
    assert_eq!(
        ent.preoccupation_lire(etab, cpe, "cpe", pre)
            .await
            .unwrap()
            .dossier_id,
        dossier
    );
    // Une préoccupation ne s'oriente qu'une fois.
    assert!(ent
        .preoccupation_orienter(etab, cpe, "cpe", pre, "veille", None)
        .await
        .is_err());
}

#[tokio::test]
async fn sans_suite_exige_un_motif_et_les_ajouts_sont_separes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    preparer(&ent, &cast).await;
    let (prof, cpe) = (cast.prof.user_id, cast.cpe.user_id);
    let a = ent
        .preoccupation_signaler(
            etab,
            prof,
            "prof",
            cast.eleve_tom_id,
            "appel",
            None,
            "protection",
            None,
            false,
            "Absent depuis trois jours.",
        )
        .await
        .unwrap();
    let b = ent
        .preoccupation_signaler(
            etab,
            prof,
            "prof",
            cast.eleve_tom_id,
            "direct",
            None,
            "protection",
            None,
            true,
            "Marques aux bras.",
        )
        .await
        .unwrap();
    assert!(ent
        .preoccupation_orienter(etab, cpe, "cpe", a, "sans_suite", None)
        .await
        .is_err());
    assert!(ent
        .preoccupation_orienter(etab, cpe, "cpe", a, "ip", Some("sans_objet"))
        .await
        .is_err());
    // L'émetteur complète sa propre préoccupation, mais ne regroupe pas.
    ent.preoccupation_ajouter(
        etab,
        prof,
        "prof",
        a,
        Some("Il est revenu ce matin."),
        None,
        None,
    )
    .await
    .unwrap();
    assert!(ent
        .preoccupation_ajouter(etab, prof, "prof", a, None, None, Some(b))
        .await
        .is_err());
    // Le destinataire regroupe et corrige l'élève ; un seul ajout à la fois.
    ent.preoccupation_ajouter(etab, cpe, "cpe", a, None, None, Some(b))
        .await
        .unwrap();
    ent.preoccupation_ajouter(etab, cpe, "cpe", a, None, Some(cast.eleve_lea_id), None)
        .await
        .unwrap();
    assert!(ent
        .preoccupation_ajouter(
            etab,
            cpe,
            "cpe",
            a,
            Some("x"),
            Some(cast.eleve_lea_id),
            None
        )
        .await
        .is_err());
    let d = ent.preoccupation_lire(etab, cpe, "cpe", a).await.unwrap();
    assert_eq!(d.complements.len(), 1);
    assert_eq!(d.regroupee_avec, vec![b]);
    ent.preoccupation_orienter(etab, cpe, "cpe", a, "sans_suite", Some("deja_connu"))
        .await
        .unwrap();
}

#[tokio::test]
async fn escalade_idempotente_et_rien_n_est_echu() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    preparer(&ent, &cast).await;
    ent.preoccupation_signaler(
        etab,
        cast.prof.user_id,
        "prof",
        cast.eleve_lea_id,
        "direct",
        None,
        "protection",
        None,
        false,
        "Récent.",
    )
    .await
    .unwrap();
    // Le passage du worker parcourt les établissements sans rien poser avant l'échéance.
    crate::service::borner_au_test(etab);
    assert_eq!(ent.preoccupations_escalader_tache().await.unwrap(), 0);
    // Rien n'est échu : aucun palier, et le rappel ne change rien.
    assert_eq!(ent.preoccupations_escalader(etab).await.unwrap(), 0);
    assert_eq!(ent.preoccupations_escalader(etab).await.unwrap(), 0);
}

/// R-SOC6 amendée : seul un danger immédiat prévient la cellule, sans détail, et seulement si le réglage est coché.
#[tokio::test]
async fn danger_immediat_previent_la_cellule_sans_detail() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    preparer(&ent, &cast).await;
    let prof = cast.prof.user_id;
    let signaler = |danger: bool| {
        ent.preoccupation_signaler(
            etab,
            prof,
            "prof",
            cast.eleve_lea_id,
            "direct",
            None,
            "protection",
            None,
            danger,
            "Elle a dit : « il me frappe ».",
        )
    };
    let avis = |pre: Uuid| {
        let pool = ent.pool_verif().clone();
        async move {
            sqlx::query_as::<_, (Uuid, String, String, Option<Uuid>)>(
                "SELECT destinataire_user_id, titre, corps, eleve_id FROM ent_notification
                  WHERE etablissement_id = $1 AND kind = 'suivi.urgent' AND source_event_id = $2",
            )
            .bind(etab)
            .bind(crate::notif_modules::uuid_stable(&format!(
                "suivi:urgent:{pre}"
            )))
            .fetch_all(&pool)
            .await
            .unwrap()
        }
    };
    let calme = signaler(false).await.unwrap();
    assert!(avis(calme).await.is_empty());
    let urgent = signaler(true).await.unwrap();
    let recus = avis(urgent).await;
    let destinataires: Vec<Uuid> = recus.iter().map(|r| r.0).collect();
    for u in [
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
    ] {
        assert!(destinataires.contains(&u), "membre de la cellule");
    }
    assert!(!destinataires.contains(&prof) && !destinataires.contains(&cast.parent_lea.user_id));
    for (_, titre, corps, eleve) in &recus {
        let texte = format!("{titre} {corps}").to_lowercase();
        for mot in ["frappe", "danger", "protection", "signalement"] {
            assert!(!texte.contains(mot), "aucun détail : {mot}");
        }
        assert!(eleve.is_none());
    }
}

/// Un membre de la cellule qui est le parent de l'élève (même sous un autre compte du même individu) ne lit ni la
/// préoccupation ni le dossier IP de son enfant : « introuvable », et rien dans ses listes.
#[tokio::test]
async fn un_parent_membre_de_la_cellule_ne_lit_pas_le_suivi_de_son_enfant() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    preparer(&ent, &cast).await;
    let (prof, cpe, dir) = (cast.prof.user_id, cast.cpe.user_id, cast.direction.user_id);
    let pre = ent
        .preoccupation_signaler(
            etab,
            prof,
            "prof",
            cast.eleve_lea_id,
            "direct",
            None,
            "protection",
            None,
            false,
            "Faits.",
        )
        .await
        .unwrap();
    let dossier = ent
        .ip_ouvrir(etab, dir, "direction", cast.eleve_lea_id, "ip")
        .await
        .unwrap();
    // Avant le lien de famille, la CPE (membre) lit.
    assert!(ent.preoccupation_lire(etab, cpe, "cpe", pre).await.is_ok());
    // La CPE et le parent de Léa sont la même personne sous deux comptes : aucun lien direct avec la CPE.
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let pose = sqlx::query(
        "INSERT INTO ent_individu_lien (id, etablissement_id, personne_a, personne_b, origine, motif_code, pose_par_user_id)
         SELECT $1, $2, LEAST(a.id, b.id), GREATEST(a.id, b.id), 'declaration_direction', 'deux_comptes', $5
           FROM ent_personne a, ent_personne b
          WHERE a.etablissement_id = $2 AND a.user_id = $3 AND b.etablissement_id = $2 AND b.user_id = $4",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(etab)
    .bind(cpe)
    .bind(cast.parent_lea.user_id)
    .bind(dir)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(pose.rows_affected(), 1);
    tx.commit().await.unwrap();
    assert!(ent.preoccupation_lire(etab, cpe, "cpe", pre).await.is_err());
    assert!(ent
        .preoccupations_file(etab, cpe, "cpe", false)
        .await
        .unwrap()
        .iter()
        .all(|l| l.id != pre));
    assert!(ent
        .ip_dossier_lire(etab, cpe, "cpe", dossier)
        .await
        .is_err());
    assert!(ent
        .ip_versions_lire(etab, cpe, "cpe", dossier)
        .await
        .is_err());
    assert!(ent
        .ip_dossiers_lister(etab, cpe, "cpe", None)
        .await
        .unwrap()
        .iter()
        .all(|d| d.id != dossier));
    assert!(ent
        .ip_ouvrir(etab, cpe, "cpe", cast.eleve_lea_id, "ip")
        .await
        .is_err());
    // La direction, sans lien avec l'élève, garde l'accès.
    assert!(ent
        .preoccupation_lire(etab, dir, "direction", pre)
        .await
        .is_ok());
    assert!(ent
        .ip_dossier_lire(etab, dir, "direction", dossier)
        .await
        .is_ok());
}

/// L'avis va à ceux qui peuvent ouvrir (ici la psychologue, pas la cellule), jamais à un membre déclaré auteur
/// présumé ni à un proche de l'élève, et ne part pas quand le réglage est décoché.
#[tokio::test]
async fn avis_de_danger_selon_le_destinataire_les_exclus_et_le_reglage() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    preparer(&ent, &cast).await;
    let (prof, cpe, dir, adm) = (
        cast.prof.user_id,
        cast.cpe.user_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    let signaler = |cercle: &'static str| {
        ent.preoccupation_signaler(
            etab,
            prof,
            "prof",
            cast.eleve_lea_id,
            "direct",
            None,
            cercle,
            None,
            true,
            "Faits.",
        )
    };
    let prevenus = |pre: Uuid| {
        let pool = ent.pool_verif().clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "SELECT destinataire_user_id FROM ent_notification
                  WHERE etablissement_id = $1 AND source_event_id = $2",
            )
            .bind(etab)
            .bind(crate::notif_modules::uuid_stable(&format!(
                "suivi:urgent:{pre}"
            )))
            .fetch_all(&pool)
            .await
            .unwrap()
        }
    };
    donner(&ent, etab, dir, &["suivi.cercles.gerer"]).await;
    // Destinataire psy : la CPE, seule membre du cercle psy, est prévenue ; la cellule ne l'est pas.
    let a_cpe = agent(&ent, etab, cpe).await;
    ent.suivi_cercle_ajouter(etab, dir, "direction", "psy", a_cpe, "titulaire")
        .await
        .unwrap();
    assert_eq!(prevenus(signaler("psy").await.unwrap()).await, vec![cpe]);
    // Membre de la cellule déclaré auteur présumé : écarté.
    let a_adm = agent(&ent, etab, adm).await;
    ent.suivi_empechement_declarer(etab, dir, "direction", a_adm, "auteur_presume", None)
        .await
        .unwrap();
    // Membre de la cellule proche de l'élève : écarté.
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id)
         SELECT $1, $2, $3, $4, p.id FROM ent_personne p WHERE p.etablissement_id = $2 AND p.user_id = $4",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(cpe)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let recus = prevenus(signaler("protection").await.unwrap()).await;
    assert!(recus.contains(&dir) && !recus.contains(&adm) && !recus.contains(&cpe));
    // Réglage décoché : rien ne part.
    let a = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id: dir,
        role: "direction",
    };
    ent.structure_parametre_definir(
        &a,
        "suivi.avis_danger_immediat",
        serde_json::json!(false),
        None,
    )
    .await
    .unwrap();
    assert!(prevenus(signaler("protection").await.unwrap())
        .await
        .is_empty());
}

/// Un professionnel nommé proche de l'élève : la préoccupation va à son cercle (ou à la cellule si le cercle n'a
/// personne d'autre). Toute la cellule proche : personne n'est prévenu et personne de proche ne lit.
#[tokio::test]
async fn un_destinataire_proche_de_l_eleve_est_contourne() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    preparer(&ent, &cast).await;
    let (prof, cpe, dir, adm) = (
        cast.prof.user_id,
        cast.cpe.user_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    donner(&ent, etab, dir, &["suivi.cercles.gerer"]).await;
    let a_cpe = agent(&ent, etab, cpe).await;
    ent.suivi_cercle_ajouter(etab, dir, "direction", "psy", a_cpe, "titulaire")
        .await
        .unwrap();
    lier(&ent, etab, cast.eleve_lea_id, cpe).await;
    let signaler = |cercle: &'static str, nomme: Option<Uuid>| {
        ent.preoccupation_signaler(
            etab,
            prof,
            "prof",
            cast.eleve_lea_id,
            "direct",
            None,
            cercle,
            nomme,
            true,
            "Faits.",
        )
    };
    let adresse = |pre: Uuid| {
        let pool = ent.pool_verif().clone();
        async move {
            sqlx::query_as::<_, (String, Option<Uuid>)>(
                "SELECT destinataire_cercle, destinataire_agent_id FROM ent_sui_preoccupation WHERE id = $1",
            )
            .bind(pre)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let pre = signaler("psy", Some(a_cpe)).await.unwrap();
    assert_eq!(adresse(pre).await, ("protection".to_string(), None));
    for u in [adm, dir] {
        lier(&ent, etab, cast.eleve_lea_id, u).await;
    }
    let pre = signaler("protection", None).await.unwrap();
    for u in [cpe, adm, dir] {
        assert!(ent
            .preoccupation_lire(etab, u, "direction", pre)
            .await
            .is_err());
    }
}

async fn lier(ent: &PgEnt, etab: Uuid, eleve: Uuid, user: Uuid) {
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id)
         SELECT $1, $2, $3, $4, p.id FROM ent_personne p WHERE p.etablissement_id = $2 AND p.user_id = $4",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

/// Un professionnel visé déclaré auteur présumé est contourné ; quand personne ne peut être prévenu,
/// l'émetteur le sait.
#[tokio::test]
async fn un_destinataire_auteur_presume_est_contourne_et_l_emetteur_sait_quand_personne_n_est_prevenu(
) {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    preparer(&ent, &cast).await;
    let prof = cast.prof.user_id;
    let signaler = || {
        ent.preoccupation_signaler_avec_accuse(
            etab,
            prof,
            "prof",
            cast.eleve_lea_id,
            "direct",
            None,
            "protection",
            None,
            true,
            "Faits.",
        )
    };
    assert!(signaler().await.unwrap().1);
    let membres: Vec<Uuid> = sqlx::query_scalar(
        "SELECT agent_id FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = 'protection' AND au IS NULL",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    // L'application refuse d'empêcher le dernier membre : le cas est posé directement en base.
    for agent in membres {
        sqlx::query(
            "INSERT INTO ent_ip_empechement (id, etablissement_id, agent_id, motif_code, du, au, declare_par_user_id)
             VALUES ($1, $2, $3, 'auteur_presume', ent_aujourdhui() - 1, NULL, $4)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(agent)
        .bind(cast.direction.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let (id, prevenu) = signaler().await.unwrap();
    assert!(!prevenu);
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND source_event_id = $2",
    )
    .bind(etab)
    .bind(crate::notif_modules::uuid_stable(&format!("suivi:urgent:{id}")))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis, 0);
}
