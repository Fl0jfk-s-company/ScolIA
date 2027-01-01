//! Socle 38 examens, lot EX16 : centre d'examen (listes reçues, chaîne des sujets nationaux, purge), tableau de bord, journal de
//! lecture des aménagements, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex16::{
    NouveauCandidatExterne, NouveauSurveillantCentre, OuvertureEnveloppes, ReceptionSujets,
    RemiseCopies,
};
use crate::examens_ex2::{NouvelleEpreuve, NouvelleSession};
use crate::service::{EntDbError, RefusMetier};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

#[tokio::test]
async fn ex16_centre_chaine_purge_tableau_bord() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, prof, par) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
    );
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let (debut_an, fin_an): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let (du, au) = (jour.max(debut_an), (jour + Duration::days(5)).min(fin_an));
    let debut = DateTime::<Utc>::from_naive_utc_and_offset(du.and_hms_opt(8, 0, 0).unwrap(), Utc);
    let titre = format!("DNB-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let nouvelle = |nature: &str| NouvelleSession {
        annee_id: None,
        nature: nature.into(),
        gabarit_code: None,
        titre: format!("{titre}-{nature}"),
        du,
        au,
        responsable_user_id: None,
        regle_notes: None,
    };
    let epreuve = |l: &str| NouvelleEpreuve {
        matiere_id: None,
        libelle: l.into(),
        nature: "ecrit".into(),
        debut,
        duree_minutes: 120,
        materiel: None,
        anonymat: None,
    };

    let centre = ent
        .examens_session_creer_for_actor(etab, adm, "administratif", nouvelle("centre_national"))
        .await
        .unwrap();
    let interne = ent
        .examens_session_creer_for_actor(etab, adm, "administratif", nouvelle("interne"))
        .await
        .unwrap();
    let ep = ent
        .examens_epreuve_ajouter_for_actor(etab, adm, "administratif", centre, epreuve("Français"))
        .await
        .unwrap();
    let ep_interne = ent
        .examens_epreuve_ajouter_for_actor(etab, adm, "administratif", interne, epreuve("Blanc"))
        .await
        .unwrap();

    // Droits : seule la gestion reçoit les listes ; une session interne n'est pas un centre.
    let c = |n: &str| NouveauCandidatExterne {
        numero: n.into(),
        nom: "Durand".into(),
        prenom: "Zoé".into(),
    };
    for (u, r) in [(cpe, "cpe"), (prof, "prof"), (par, "parent")] {
        assert!(
            interdit(
                ent.examens_centre_candidats_recevoir_for_actor(etab, u, r, centre, vec![c("A1")])
                    .await
            ),
            "{r}"
        );
        assert!(
            interdit(ent.examens_centre_suivi_for_actor(etab, u, r, centre).await),
            "{r}"
        );
    }
    assert!(conflit(
        ent.examens_centre_candidats_recevoir_for_actor(
            etab,
            adm,
            "administratif",
            interne,
            vec![c("A1")]
        )
        .await
    ));
    assert!(refus(
        ent.examens_centre_candidats_recevoir_for_actor(etab, adm, "administratif", centre, vec![])
            .await
    ));
    assert!(refus(
        ent.examens_centre_candidats_recevoir_for_actor(
            etab,
            adm,
            "administratif",
            centre,
            vec![NouveauCandidatExterne {
                numero: " ".into(),
                ..c("x")
            }]
        )
        .await
    ));

    // Listes reçues : idempotentes.
    assert_eq!(
        ent.examens_centre_candidats_recevoir_for_actor(
            etab,
            adm,
            "administratif",
            centre,
            vec![c("A1"), c("A2")]
        )
        .await
        .unwrap(),
        2
    );
    assert_eq!(
        ent.examens_centre_candidats_recevoir_for_actor(
            etab,
            adm,
            "administratif",
            centre,
            vec![c("A1")]
        )
        .await
        .unwrap(),
        0
    );
    let parent = NouveauSurveillantCentre {
        user_id: Some(cast.parent_lea.user_id),
        nom: "Durand".into(),
        prenom: "Eve".into(),
    };
    assert!(refus(
        ent.examens_centre_surveillants_recevoir_for_actor(etab, adm, "administratif", centre, vec![parent]).await
    ));
    let s = NouveauSurveillantCentre {
        user_id: Some(prof),
        nom: "Martin".into(),
        prenom: "Luc".into(),
    };
    assert_eq!(
        ent.examens_centre_surveillants_recevoir_for_actor(
            etab,
            adm,
            "administratif",
            centre,
            vec![s.clone()]
        )
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        ent.examens_centre_surveillants_recevoir_for_actor(
            etab,
            adm,
            "administratif",
            centre,
            vec![s]
        )
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        ent.examens_centre_candidats_for_actor(etab, adm, "administratif", centre)
            .await
            .unwrap()
            .len(),
        2
    );

    // Chaîne des sujets : réception, puis ouverture, puis remise des copies ; jamais dans le désordre.
    let t0 = Utc::now() - Duration::hours(3);
    let reception = |t: DateTime<Utc>, a: Uuid, b: Uuid| ReceptionSujets {
        recu_le: t,
        coffre: "Coffre du bureau 2".into(),
        temoin_1: a,
        temoin_2: b,
    };
    let ouverture = |t: DateTime<Utc>, intacts: bool, obs: Option<&str>| OuvertureEnveloppes {
        ouverte_le: t,
        temoin_1: dir,
        temoin_2: adm,
        scelles_intacts: intacts,
        observation: obs.map(Into::into),
    };
    let remise = |t: DateTime<Utc>| RemiseCopies {
        remis_le: t,
        nombre_copies: 24,
        remis_a: "Centre de correction".into(),
    };
    assert!(
        refus(
            ent.examens_centre_reception_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                reception(t0, dir, dir)
            )
            .await
        ),
        "deux témoins distincts"
    );
    assert!(
        refus(
            ent.examens_centre_reception_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                reception(t0, dir, cast.parent_lea.user_id)
            )
            .await
        ),
        "un parent n'est pas témoin"
    );
    assert!(
        conflit(
            ent.examens_centre_reception_for_actor(
                etab,
                adm,
                "administratif",
                ep_interne,
                reception(t0, dir, adm)
            )
            .await
        ),
        "épreuve hors centre"
    );
    assert!(
        conflit(
            ent.examens_centre_ouverture_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                ouverture(t0 + Duration::hours(1), true, None)
            )
            .await
        ),
        "pas encore reçus"
    );
    assert!(
        conflit(
            ent.examens_centre_bordereau_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                remise(t0 + Duration::hours(2))
            )
            .await
        ),
        "pas encore ouverts"
    );
    ent.examens_centre_reception_for_actor(etab, adm, "administratif", ep, reception(t0, dir, adm))
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_centre_reception_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                reception(t0, dir, adm)
            )
            .await
        ),
        "une seule réception"
    );
    assert!(
        refus(
            ent.examens_centre_ouverture_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                ouverture(t0 + Duration::hours(1), false, None)
            )
            .await
        ),
        "scellés abîmés : observation obligatoire"
    );
    assert!(
        conflit(
            ent.examens_centre_ouverture_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                ouverture(t0 - Duration::hours(1), true, None)
            )
            .await
        ),
        "ouverture avant réception"
    );
    ent.examens_centre_ouverture_for_actor(
        etab,
        adm,
        "administratif",
        ep,
        ouverture(
            t0 + Duration::hours(1),
            false,
            Some("Un scellé déchiré, constaté par les témoins"),
        ),
    )
    .await
    .unwrap();
    assert!(
        conflit(
            ent.examens_centre_bordereau_for_actor(etab, adm, "administratif", ep, remise(t0))
                .await
        ),
        "remise avant ouverture"
    );
    assert!(refus(
        ent.examens_centre_bordereau_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            RemiseCopies {
                nombre_copies: -1,
                ..remise(t0 + Duration::hours(2))
            }
        )
        .await
    ));
    ent.examens_centre_bordereau_for_actor(
        etab,
        adm,
        "administratif",
        ep,
        remise(t0 + Duration::hours(2)),
    )
    .await
    .unwrap();
    let suivi = ent
        .examens_centre_suivi_for_actor(etab, adm, "administratif", centre)
        .await
        .unwrap();
    assert_eq!(
        (
            suivi.candidats_exterieurs,
            suivi.surveillants_convoques,
            suivi.purgee
        ),
        (2, 1, false)
    );
    assert_eq!(
        suivi
            .epreuves
            .iter()
            .find(|e| e.epreuve_id == ep)
            .unwrap()
            .etape,
        "terminee"
    );
    // La chaîne est en ajout seul.
    assert!(sqlx::query(
        "UPDATE ent_exa_centre_reception SET coffre = 'x' WHERE etablissement_id = $1"
    )
    .bind(etab)
    .execute(pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_exa_centre_bordereau WHERE etablissement_id = $1")
            .bind(etab)
            .execute(pool)
            .await
            .is_err()
    );

    // Purge : refusée tant que la session n'est pas terminée, y compris directement en base.
    assert!(conflit(
        ent.examens_centre_purger_for_actor(etab, adm, "administratif", centre)
            .await
    ));
    assert!(sqlx::query(
        "DELETE FROM ent_exa_centre_candidat WHERE etablissement_id = $1 AND session_id = $2"
    )
    .bind(etab)
    .bind(centre)
    .execute(pool)
    .await
    .is_err());
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_exa_session SET du = $3, au = $4 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(centre)
    .bind(jour - Duration::days(10))
    .bind(jour - Duration::days(2))
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    for (u, r) in [(cpe, "cpe"), (prof, "prof")] {
        assert!(
            interdit(
                ent.examens_centre_purger_for_actor(etab, u, r, centre)
                    .await
            ),
            "{r}"
        );
    }
    let p = ent
        .examens_centre_purger_for_actor(etab, adm, "administratif", centre)
        .await
        .unwrap();
    assert_eq!((p.candidats, p.surveillants), (2, 1));
    assert!(
        conflit(
            ent.examens_centre_purger_for_actor(etab, adm, "administratif", centre)
                .await
        ),
        "déjà purgée"
    );
    assert!(ent
        .examens_centre_candidats_for_actor(etab, adm, "administratif", centre)
        .await
        .unwrap()
        .is_empty());
    assert!(
        ent.examens_centre_suivi_for_actor(etab, adm, "administratif", centre)
            .await
            .unwrap()
            .purgee
    );
    // Rapport de purge : droit de conformité (direction), pas le secrétariat.
    assert!(ent
        .examens_purges_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .any(|x| x.session_id == centre));
    assert!(interdit(
        ent.examens_purges_for_actor(etab, cpe, "cpe").await
    ));

    // Tableau de bord : calculé, jamais écrit ; la session interne sans salle n'est pas prête.
    assert!(interdit(
        ent.examens_tableau_bord_for_actor(etab, prof, "prof").await
    ));
    let tb = ent
        .examens_tableau_bord_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    let l = tb
        .lignes
        .iter()
        .find(|x| x.session_id == interne)
        .expect("la session interne figure au tableau");
    assert!(!l.prete && l.problemes.iter().any(|p| p == "epreuve_sans_salle"));
    assert!(
        tb.indicateurs.sessions >= 2 && tb.indicateurs.sessions_pretes <= tb.indicateurs.sessions
    );

    // Registre des traitements : droit de conformité, tables du socle seulement.
    assert!(interdit(
        ent.examens_registre_traitements_for_actor(etab, adm, "administratif")
            .await
    ));
    let reg = ent
        .examens_registre_traitements_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(
        reg.iter().all(|x| x.table.starts_with("ent_exa_"))
            && reg.iter().any(|x| x.table == "ent_exa_centre_candidat")
    );
}

#[tokio::test]
async fn ex16_journal_de_lecture_des_amenagements_et_donnees_eleve() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, prof) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.prof.user_id,
    );
    let lea = cast.eleve_lea_id;
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();

    // Une décision d'aménagement d'examen existe pour Léa ; sa lecture par la gestion est journalisée.
    let decision = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_exa_amenagement_decision (id, etablissement_id, eleve_id, examen_code, session_libelle, autorite, decide_le, saisie_par) VALUES ($1, $2, $3, 'dnb', 'DNB', 'MDPH', ent_aujourdhui_etab($2), $4)")
        .bind(decision).bind(etab).bind(lea).bind(adm).execute(pool).await.unwrap();
    assert!(interdit(
        ent.examens_decisions_for_actor(etab, prof, "prof", lea)
            .await
    ));
    let avant = ent
        .examens_lectures_amenagement_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap()
        .len();
    let lues = ent
        .examens_decisions_for_actor(etab, adm, "administratif", lea)
        .await
        .unwrap();
    assert!(lues.iter().any(|d| d.id == decision));
    let apres = ent
        .examens_lectures_amenagement_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap();
    assert!(
        apres.len() > avant
            && apres
                .iter()
                .any(|x| x.decision_id == decision && x.lecteur_id == adm)
    );
    // Le journal n'est pas lisible par le secrétariat ni par un professeur, et ne se réécrit pas.
    assert!(interdit(
        ent.examens_lectures_amenagement_for_actor(etab, adm, "administratif", lea)
            .await
    ));
    assert!(interdit(
        ent.examens_lectures_amenagement_for_actor(etab, prof, "prof", lea)
            .await
    ));
    assert!(sqlx::query(
        "UPDATE ent_exa_amenagement_lecture SET lecteur_id = $2 WHERE etablissement_id = $1"
    )
    .bind(etab)
    .bind(dir)
    .execute(pool)
    .await
    .is_err());

    // Données conservées sur l'élève : nombres par rubrique, gestion seulement.
    let d = ent
        .examens_donnees_eleve_for_actor(etab, adm, "administratif", lea)
        .await
        .unwrap();
    assert!(d
        .iter()
        .any(|r| r.rubrique == "decisions_amenagement" && r.nombre >= 1));
    assert!(interdit(
        ent.examens_donnees_eleve_for_actor(etab, prof, "prof", lea)
            .await
    ));
}

#[tokio::test]
async fn ex16_reussite_agregee_et_lectures_de_l_assistant() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm) = (cast.direction.user_id, cast.administratif.user_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let session = format!("S-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(pool).await.unwrap();
    // Six présents, quatre admis : 67 %.
    for (i, decision) in ["admis", "admis", "admis", "admis_apres_second_groupe", "ajourne", "ajourne", "absent"].iter().enumerate() {
        let eleve = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1,$2,'Reussite',$3,'actif',now(),now())")
            .bind(eleve).bind(etab).bind(format!("R{i}")).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO ent_exa_resultat_officiel (id, etablissement_id, eleve_id, examen_code, session_libelle, decision, date_resultat, source, saisi_par)
                     VALUES ($1,$2,$3,'brevet',$4,$5,$6,'saisie',$7)")
            .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(&session).bind(decision).bind(jour).bind(adm).execute(pool).await.unwrap();
    }
    let t = ent.examens_tableau_bord_for_actor(etab, dir, "direction").await.unwrap();
    let r = t.reussite.iter().find(|r| r.session_libelle == session).expect("session dans le tableau");
    assert_eq!((r.presents, r.admis, r.taux_pct), (Some(6), Some(4), Some(67)));

    // Sous cinq présents : rien n'est montré.
    let petite = format!("{session}-p");
    let eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1,$2,'Reussite','Seul','actif',now(),now())")
        .bind(eleve).bind(etab).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_exa_resultat_officiel (id, etablissement_id, eleve_id, examen_code, session_libelle, decision, date_resultat, source, saisi_par)
                 VALUES ($1,$2,$3,'brevet',$4,'admis',$5,'saisie',$6)")
        .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(&petite).bind(jour).bind(adm).execute(pool).await.unwrap();
    let t = ent.examens_tableau_bord_for_actor(etab, dir, "direction").await.unwrap();
    let r = t.reussite.iter().find(|r| r.session_libelle == petite).expect("petite session listée");
    assert_eq!((r.presents, r.admis, r.taux_pct), (None, None, None));

    // Assistant actif et fonctions ouvertes par l'établissement : sans modèle branché, la lecture seule répond.
    let admin = cast.admin.user_id;
    ent.ia_parametrer(etab, admin, "admin", &crate::ia_repo::IaReglageModif { actif: Some(true), formation_obligatoire: Some(false), ..Default::default() }).await.unwrap();
    for code in ["examens.plan_controler", "examens.mesure_expliquer"] {
        ent.ia_tache_ouvrir(etab, admin, "admin", code, ent_ia::Profil::Personnel, true, None).await.unwrap();
    }
    // Assistant : la gestion lit le contrôle des plans ; un parent ne peut pas ; le surveillant sans salle le sait.
    let c = ent.ia_tache_executer(etab, dir, "direction", "examens.plan_controler").await.unwrap();
    assert!(!c.avec_modele && !c.texte.is_empty(), "{c:?}");
    assert!(ent.ia_tache_executer(etab, cast.parent_lea.user_id, "parent", "examens.plan_controler").await.is_err());
    let m = ent.ia_tache_executer(etab, cast.cpe.user_id, "cpe", "examens.mesure_expliquer").await.unwrap();
    assert!(m.texte.contains("aucune surveillance") || m.texte.contains("vos salles"), "{m:?}");
}
