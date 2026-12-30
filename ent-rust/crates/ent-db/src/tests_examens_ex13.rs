//! Socle 38 examens, lot EX13 : résultats officiels, publication à la date nationale, diplômes, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex1::NouvelleDate;
use crate::examens_ex13::{LigneResultat, LotResultats, RemiseDiplome};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn ligne(ine: &str, decision: &str, mention: Option<&str>, moyenne: Option<f64>) -> LigneResultat {
    LigneResultat {
        ine: Some(ine.into()),
        eleve_id: None,
        decision: decision.into(),
        mention: mention.map(Into::into),
        moyenne,
    }
}

/// Date de naissance posée sans passer par le circuit d'identité (hors du périmètre testé).
async fn naitre(ent: &PgEnt, etab: Uuid, eleve: Uuid, naissance: NaiveDate) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    let n = sqlx::query(
        "UPDATE ent_eleve SET date_naissance = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .bind(naissance)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(n.rows_affected(), 1);
    tx.commit().await.unwrap();
}

/// Nombre de résultats de cet élève et de cette session lus par l'acteur dans « mes résultats ».
async fn lus(
    ent: &PgEnt,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    eleve: Uuid,
    session: &str,
) -> usize {
    let l = ent
        .examens_mes_resultats_for_actor(etab, acteur, role)
        .await
        .unwrap();
    l.iter()
        .filter(|r| r.eleve_id == eleve && r.session_libelle == session)
        .count()
}

#[tokio::test]
async fn ex13_resultats_publication_diplomes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, par) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    naitre(&ent, etab, lea, jour - Duration::days(16 * 366)).await;
    let sfx = Uuid::new_v4().simple().to_string()[..8].to_string();
    let ine_de = |e: Uuid| {
        let sfx = sfx.clone();
        async move {
            // L'INE de `ent_eleve` est une projection de `ent_eleve_identifiant` : on enregistre l'identifiant si l'élève n'en a pas.
            let actuel: Option<String> = sqlx::query_scalar(
                "SELECT ine FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(e)
            .fetch_one(pool)
            .await
            .unwrap();
            if let Some(i) = actuel.filter(|i| !i.trim().is_empty()) {
                return i;
            }
            let valeur = format!("X{}{}", sfx, &e.simple().to_string()[..6]).to_uppercase();
            sqlx::query("INSERT INTO ent_eleve_identifiant (id, etablissement_id, eleve_id, systeme, valeur, statut, provenance, valide_du) VALUES ($1, $2, $3, 'INE', $4, 'confirme', 'saisie', ent_aujourdhui_etab($2))")
                .bind(Uuid::new_v4()).bind(etab).bind(e).bind(&valeur).execute(pool).await.unwrap();
            sqlx::query_scalar("SELECT ine FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(e)
                .fetch_one(pool)
                .await
                .unwrap()
        }
    };
    let (ine_lea, ine_tom) = (ine_de(lea).await, ine_de(tom).await);
    let session = format!("S-{sfx}");
    let lot = |lignes: Vec<LigneResultat>| LotResultats {
        examen_code: "brevet".into(),
        session_libelle: session.clone(),
        date_resultat: jour,
        tableur: true,
        lignes,
    };

    // Droits : seuls les gestionnaires.
    for (u, r) in [(cpe, "cpe"), (par, "parent")] {
        assert!(
            interdit(
                ent.examens_resultats_importer_for_actor(
                    etab,
                    u,
                    r,
                    lot(vec![ligne(&ine_lea, "admis", None, None)])
                )
                .await
            ),
            "{r}"
        );
        assert!(
            interdit(
                ent.examens_resultats_publier_for_actor(etab, u, r, "brevet", &session)
                    .await
            ),
            "{r}"
        );
        assert!(
            interdit(
                ent.examens_resultats_for_actor(etab, u, r, "brevet", &session)
                    .await
            ),
            "{r}"
        );
        assert!(
            interdit(
                ent.examens_diplomes_recevoir_for_actor(etab, u, r, "brevet", &session)
                    .await
            ),
            "{r}"
        );
    }
    assert!(interdit(
        ent.examens_mes_resultats_for_actor(etab, cpe, "cpe").await
    ));
    // Lot invalide en bloc, puis lignes rejetées une à une (CEX-41).
    assert!(refus(
        ent.examens_resultats_importer_for_actor(etab, adm, "administratif", lot(vec![]))
            .await
    ));
    let b = ent
        .examens_resultats_importer_for_actor(
            etab,
            adm,
            "administratif",
            lot(vec![
                ligne("INE-INCONNU", "admis", None, None),
                ligne(&ine_lea, "dormeur", None, None),
                ligne(&ine_lea, "ajourne", Some("bien"), None),
                ligne(&ine_lea, "admis", None, Some(25.0)),
                ligne(&ine_lea, "admis", Some("bien"), Some(14.5)),
                ligne(&ine_lea, "admis", None, None),
                ligne(&ine_tom, "second_groupe", None, None),
            ]),
        )
        .await
        .unwrap();
    assert_eq!((b.crees, b.mis_a_jour), (2, 0), "{:?}", b.rejetes);
    assert_eq!(
        b.rejetes.iter().map(|r| r.ligne).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 6],
        "INE inconnu, décision, mention sans admis, moyenne, doublon"
    );
    // Rejouable avant publication : correction.
    let b = ent
        .examens_resultats_importer_for_actor(
            etab,
            adm,
            "administratif",
            lot(vec![ligne(
                &ine_lea,
                "admis",
                Some("tres_bien"),
                Some(16.0),
            )]),
        )
        .await
        .unwrap();
    assert_eq!((b.crees, b.mis_a_jour, b.rejetes.len()), (0, 1, 0));
    let l = ent
        .examens_resultats_for_actor(etab, dir, "direction", "brevet", &session)
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert!(l.iter().any(|r| r.eleve_id == lea
        && r.mention.as_deref() == Some("tres_bien")
        && r.publie_le.is_none()));

    // R-EX25 : rien n'est visible, et la publication est refusée tant que la date nationale n'est pas atteinte.
    assert!(ent
        .examens_mes_resultats_for_actor(etab, par, "parent")
        .await
        .unwrap()
        .iter()
        .all(|r| r.session_libelle != session));
    assert!(
        refus(
            ent.examens_resultats_publier_for_actor(etab, adm, "administratif", "bts", &session)
                .await
        ),
        "pas de date nationale pour ce diplôme"
    );
    assert!(
        conflit(
            ent.examens_resultats_publier_for_actor(etab, adm, "administratif", "brevet", &session)
                .await
        ),
        "aucune date paramétrée"
    );
    let date = |le: NaiveDate| NouvelleDate {
        annee_id: None,
        nature: "resultats_dnb".into(),
        le,
        heure: None,
        libelle: "Résultats du brevet".into(),
        source: "Calendrier national (test)".into(),
        remplace: None,
    };
    // La date nationale d'une année passée, restée au calendrier, n'ouvre pas la session de cette année.
    let debut: NaiveDate = sqlx::query_scalar(
        "SELECT min(date_debut) FROM ent_annee_scolaire WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    let passee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, $4, $5)")
        .bind(passee).bind(etab).bind(format!("Passée {sfx}")).bind(debut - Duration::days(365)).bind(debut - Duration::days(1)).execute(pool).await.unwrap();
    ent.examens_date_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        NouvelleDate {
            annee_id: Some(passee),
            ..date(debut - Duration::days(55))
        },
    )
    .await
    .unwrap();
    assert!(
        conflit(
            ent.examens_resultats_publier_for_actor(etab, adm, "administratif", "brevet", &session)
                .await
        ),
        "date nationale d'une année passée"
    );
    let futur = ent
        .examens_date_ajouter_for_actor(etab, adm, "administratif", date(jour + Duration::days(20)))
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_resultats_publier_for_actor(etab, adm, "administratif", "brevet", &session)
                .await
        ),
        "date nationale dans le futur (CEX-42)"
    );
    ent.examens_date_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        NouvelleDate {
            remplace: Some(futur),
            ..date(jour)
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.examens_resultats_publier_for_actor(etab, adm, "administratif", "brevet", &session)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        ent.examens_resultats_publier_for_actor(etab, adm, "administratif", "brevet", &session)
            .await
            .unwrap(),
        0,
        "rejouable"
    );
    // Un résultat daté du futur ne se publie pas, même quand la date nationale est atteinte.
    let session_future = format!("{session}-f");
    let lot_futur = LotResultats {
        session_libelle: session_future.clone(),
        date_resultat: jour + Duration::days(10),
        ..lot(vec![ligne(&ine_lea, "admis", None, None)])
    };
    assert_eq!(
        ent.examens_resultats_importer_for_actor(etab, adm, "administratif", lot_futur)
            .await
            .unwrap()
            .crees,
        1
    );
    assert!(
        conflit(
            ent.examens_resultats_publier_for_actor(
                etab,
                adm,
                "administratif",
                "brevet",
                &session_future
            )
            .await
        ),
        "résultat daté du futur"
    );

    // Année finie début juillet, date nationale quatre jours après sa fin : la date et le résultat restent ceux de cette année.
    let courte = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, $4, $5)")
        .bind(courte).bind(etab).bind(format!("Courte {sfx}")).bind(debut - Duration::days(731)).bind(debut - Duration::days(423)).execute(pool).await.unwrap();
    let nationale = debut - Duration::days(419);
    let session_courte = format!("{session}-c");
    let lot_court = LotResultats {
        session_libelle: session_courte.clone(),
        date_resultat: nationale,
        ..lot(vec![ligne(&ine_lea, "admis", None, None)])
    };
    assert_eq!(
        ent.examens_resultats_importer_for_actor(etab, adm, "administratif", lot_court)
            .await
            .unwrap()
            .crees,
        1
    );
    assert!(
        conflit(
            ent.examens_resultats_publier_for_actor(
                etab,
                adm,
                "administratif",
                "brevet",
                &session_courte
            )
            .await
        ),
        "les dates des années suivantes n'ouvrent pas celle-ci"
    );
    ent.examens_date_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        NouvelleDate {
            annee_id: Some(courte),
            ..date(nationale)
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.examens_resultats_publier_for_actor(
            etab,
            adm,
            "administratif",
            "brevet",
            &session_courte
        )
        .await
        .unwrap(),
        1,
        "date nationale après la fin de l'année"
    );

    // La famille voit le résultat de son enfant mineur, jamais celui d'un autre élève.
    let mes: Vec<_> = ent
        .examens_mes_resultats_for_actor(etab, par, "parent")
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.session_libelle == session)
        .collect();
    assert!(
        mes.iter().all(|r| r.eleve_id == lea)
            && mes
                .iter()
                .any(|r| r.decision == "admis" && r.mention.as_deref() == Some("tres_bien"))
    );

    // Lien sans droit aux notes, puis élève majeur, puis émancipé (CEX-39) : le titulaire ne lit rien, l'élève lit toujours.
    let u_lea = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at) VALUES ($1, $2, 'x', 'Élève', now(), now())")
        .bind(u_lea).bind(format!("ex13-{}@ent.lab", u_lea.simple())).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'eleve', now())").bind(u_lea).bind(etab).execute(pool).await.unwrap();
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(lea)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id, created_at) VALUES ($1, $2, $3, now())").bind(etab).bind(lea).bind(u_lea).execute(pool).await.unwrap();
    let droit_notes = |ouvert: bool| async move {
        let n = sqlx::query("UPDATE ent_eleve_lien SET peut_voir_notes = $4 WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3").bind(etab).bind(lea).bind(par).bind(ouvert).execute(pool).await.unwrap();
        assert_eq!(n.rows_affected(), 1);
    };
    droit_notes(false).await;
    assert_eq!(
        lus(&ent, etab, par, "parent", lea, &session).await,
        0,
        "lien sans droit aux notes"
    );
    droit_notes(true).await;
    assert_eq!(lus(&ent, etab, par, "parent", lea, &session).await, 1);
    // Parent visé par une interdiction (D-342) : rien, comme pour les notes, sauf réglage de l'établissement.
    let personne: Uuid = sqlx::query_scalar("SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab).bind(lea).bind(par).fetch_one(pool).await.unwrap();
    let interdiction = ent
        .poser_interdiction_for_actor(
            etab,
            dir,
            "direction",
            lea,
            &crate::dossier_personnes::InterdictionSaisie {
                personne_id: Some(personne),
                objet: vec!["contact_eleve".into()],
                fondement: "decision_justice".into(),
                consigne: "Prévenir la direction".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        lus(&ent, etab, par, "parent", lea, &session).await,
        0,
        "parent interdit"
    );
    ent.lever_interdiction_for_actor(etab, dir, "direction", interdiction, "fin du test")
        .await
        .unwrap();
    assert_eq!(lus(&ent, etab, par, "parent", lea, &session).await, 1);
    naitre(&ent, etab, lea, jour - Duration::days(19 * 366)).await;
    assert_eq!(
        lus(&ent, etab, par, "parent", lea, &session).await,
        0,
        "élève majeur"
    );
    assert_eq!(
        lus(&ent, etab, u_lea, "eleve", lea, &session).await,
        1,
        "le majeur lit son résultat"
    );
    naitre(&ent, etab, lea, jour - Duration::days(16 * 366)).await;
    assert_eq!(lus(&ent, etab, par, "parent", lea, &session).await, 1);
    sqlx::query("INSERT INTO ent_eleve_capacite (id, etablissement_id, eleve_id, nature, du, piece_document_id) VALUES ($1, $2, $3, 'emancipation', $4, $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(lea).bind(jour - Duration::days(1)).bind(Uuid::new_v4()).execute(pool).await.unwrap();
    assert_eq!(
        lus(&ent, etab, par, "parent", lea, &session).await,
        0,
        "élève émancipé"
    );
    assert_eq!(
        lus(&ent, etab, u_lea, "eleve", lea, &session).await,
        1,
        "l'émancipé lit son résultat"
    );

    // Second groupe déjà publié : la décision finale, visible aussitôt, ne peut pas être datée du futur.
    let lot_final = LotResultats {
        date_resultat: jour + Duration::days(10),
        ..lot(vec![ligne(
            &ine_tom,
            "admis_apres_second_groupe",
            None,
            None,
        )])
    };
    let b = ent
        .examens_resultats_importer_for_actor(etab, adm, "administratif", lot_final)
        .await
        .unwrap();
    assert_eq!(
        (b.crees, b.mis_a_jour, b.rejetes.len()),
        (0, 0, 1),
        "décision finale datée du futur"
    );
    assert!(sqlx::query("UPDATE ent_exa_resultat_officiel SET decision = 'admis_apres_second_groupe', date_resultat = $3 WHERE eleve_id = $1 AND session_libelle = $2")
        .bind(tom).bind(&session).bind(jour + Duration::days(10)).execute(pool).await.is_err(), "garde SQL : publié et daté du futur");

    // Après publication : plus de correction, sauf le second groupe.
    let b = ent
        .examens_resultats_importer_for_actor(
            etab,
            adm,
            "administratif",
            lot(vec![
                ligne(&ine_lea, "ajourne", None, None),
                ligne(
                    &ine_tom,
                    "admis_apres_second_groupe",
                    Some("assez_bien"),
                    Some(10.5),
                ),
            ]),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            b.mis_a_jour,
            b.rejetes.iter().map(|r| r.ligne).collect::<Vec<_>>()
        ),
        (1, vec![1])
    );
    assert!(sqlx::query("UPDATE ent_exa_resultat_officiel SET decision = 'ajourne' WHERE eleve_id = $1 AND session_libelle = $2").bind(lea).bind(&session).execute(pool).await.is_err());
    assert!(sqlx::query("UPDATE ent_exa_resultat_officiel SET publie_le = NULL, publie_par = NULL WHERE eleve_id = $1 AND session_libelle = $2").bind(lea).bind(&session).execute(pool).await.is_err(), "la publication ne se défait pas");
    assert!(
        sqlx::query("DELETE FROM ent_exa_resultat_officiel WHERE eleve_id = $1")
            .bind(lea)
            .execute(pool)
            .await
            .is_err()
    );

    // Fusion de fiches : l'élève d'un résultat publié ne change que sous le drapeau de fusion, et rien d'autre avec lui.
    let conserve = cast
        .eleves
        .iter()
        .find(|e| e.id != lea && e.id != tom)
        .expect("un troisième élève")
        .id;
    let deplacer = "UPDATE ent_exa_resultat_officiel SET eleve_id = $1 WHERE eleve_id = $2 AND session_libelle = $3";
    assert!(
        sqlx::query(deplacer)
            .bind(conserve)
            .bind(lea)
            .bind(&session)
            .execute(pool)
            .await
            .is_err(),
        "hors fusion, l'élève ne change pas"
    );
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.fusion_eleve', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query(deplacer)
            .bind(conserve)
            .bind(lea)
            .bind(&session)
            .execute(&mut *tx)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    assert!(sqlx::query("UPDATE ent_exa_resultat_officiel SET eleve_id = $1, mention = NULL WHERE eleve_id = $2 AND session_libelle = $3")
        .bind(lea).bind(conserve).bind(&session).execute(&mut *tx).await.is_err(), "la fusion ne corrige pas le résultat");
    tx.rollback().await.unwrap();

    // Diplômes : réception des admis publiés, remise une fois, mandataire nommé (CEX-44), non retirés.
    assert!(interdit(
        ent.examens_diplomes_for_actor(etab, cpe, "cpe", "brevet", &session, false)
            .await
    ));
    assert_eq!(
        ent.examens_diplomes_recevoir_for_actor(etab, adm, "administratif", "brevet", &session)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        ent.examens_diplomes_recevoir_for_actor(etab, adm, "administratif", "brevet", &session)
            .await
            .unwrap(),
        0,
        "rejouable"
    );
    let d = ent
        .examens_diplomes_for_actor(etab, adm, "administratif", "brevet", &session, true)
        .await
        .unwrap();
    assert_eq!(d.len(), 2);
    let id = d.iter().find(|x| x.eleve_id == lea).unwrap().id;
    let remise = |mode: &str, t: Option<&str>| RemiseDiplome {
        mode: mode.into(),
        tiers_nom: t.map(Into::into),
    };
    assert!(refus(
        ent.examens_diplome_remettre_for_actor(
            etab,
            adm,
            "administratif",
            id,
            remise("pigeon", None)
        )
        .await
    ));
    assert!(
        refus(
            ent.examens_diplome_remettre_for_actor(
                etab,
                adm,
                "administratif",
                id,
                remise("mandataire", None)
            )
            .await
        ),
        "un mandataire est nommé"
    );
    assert!(refus(
        ent.examens_diplome_remettre_for_actor(
            etab,
            adm,
            "administratif",
            id,
            remise("courrier", Some("M. X"))
        )
        .await
    ));
    assert!(interdit(
        ent.examens_diplome_remettre_for_actor(etab, cpe, "cpe", id, remise("courrier", None))
            .await
    ));
    ent.examens_diplome_remettre_for_actor(
        etab,
        adm,
        "administratif",
        id,
        remise("mandataire", Some("Mme Y, tante")),
    )
    .await
    .unwrap();
    assert!(
        conflit(
            ent.examens_diplome_remettre_for_actor(
                etab,
                adm,
                "administratif",
                id,
                remise("courrier", None)
            )
            .await
        ),
        "remis une seule fois"
    );
    assert!(matches!(
        ent.examens_diplome_remettre_for_actor(
            etab,
            adm,
            "administratif",
            Uuid::new_v4(),
            remise("courrier", None)
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert_eq!(
        ent.examens_diplomes_for_actor(etab, adm, "administratif", "brevet", &session, true)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(sqlx::query("DELETE FROM ent_exa_diplome WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .is_err());
    // Un ajourné n'a pas de diplôme, même par accès direct.
    let tiers = cast
        .eleves
        .iter()
        .find(|e| e.id != lea && e.id != tom)
        .expect("un troisième élève")
        .id;
    let session2 = format!("{session}-b");
    let ine3 = ine_de(tiers).await;
    let lot2 = LotResultats {
        examen_code: "brevet".into(),
        session_libelle: session2.clone(),
        date_resultat: jour,
        tableur: false,
        lignes: vec![ligne(&ine3, "ajourne", None, Some(7.0))],
    };
    assert_eq!(
        ent.examens_resultats_importer_for_actor(etab, adm, "administratif", lot2)
            .await
            .unwrap()
            .crees,
        1
    );
    assert_eq!(
        ent.examens_resultats_publier_for_actor(etab, adm, "administratif", "brevet", &session2)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.examens_diplomes_recevoir_for_actor(etab, adm, "administratif", "brevet", &session2)
            .await
            .unwrap(),
        0
    );
    assert!(sqlx::query("INSERT INTO ent_exa_diplome (id, etablissement_id, resultat_id, recu_le, recu_par) SELECT gen_random_uuid(), etablissement_id, id, ent_aujourdhui_etab(etablissement_id), $2 FROM ent_exa_resultat_officiel WHERE eleve_id = $1 AND session_libelle = $3")
        .bind(tiers).bind(adm).bind(&session2).execute(pool).await.is_err(), "l'ajourné n'a pas de diplôme");
}
