//! Socle 38 examens, lot EX8 : copies, répartition, anonymat, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex2::{CiblePublic, NouvelleEpreuve, NouvelleSession};
use crate::examens_ex3::NouvelleSalle;
use crate::examens_ex6::{Emargement, Sortie};
use crate::service::{EntDbError, RefusMetier};
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

#[tokio::test]
async fn ex8_copies_repartition_anonymat() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, cpe, par, prof) = (
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.prof.user_id,
    );
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let (debut_an, fin_an): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let midi = DateTime::<Utc>::from_naive_utc_and_offset(jour.and_hms_opt(11, 0, 0).unwrap(), Utc);
    let sid = ent
        .examens_session_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleSession {
                annee_id: None,
                nature: "interne".into(),
                gabarit_code: None,
                titre: format!("C-{}", &Uuid::new_v4().simple().to_string()[..8]),
                du: jour.max(debut_an),
                au: jour.min(fin_an).max(jour.max(debut_an)),
                responsable_user_id: None,
                regle_notes: None,
            },
        )
        .await
        .unwrap();
    let ep = ent
        .examens_epreuve_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            NouvelleEpreuve {
                matiere_id: None,
                libelle: "Français".into(),
                nature: "ecrit".into(),
                debut: midi,
                duree_minutes: 60,
                materiel: None,
                anonymat: Some(true),
            },
        )
        .await
        .unwrap();
    for e in [lea, tom] {
        ent.examens_public_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            CiblePublic {
                niveau_id: None,
                classe_id: None,
                groupe_id: None,
                eleve_id: Some(e),
            },
        )
        .await
        .unwrap();
    }
    let site = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Site EX8')").bind(site).bind(etab).bind(format!("EX8-{}", &site.simple().to_string()[..8])).execute(pool).await.unwrap();
    let salle_id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_salle (id, etablissement_id, code, libelle, capacite, actif, site_id, created_by_user_id) VALUES ($1, $2, $3, 'Salle EX8', 30, true, $4, $5)")
        .bind(salle_id).bind(etab).bind(format!("EX8-{}", &salle_id.simple().to_string()[..8])).bind(site).bind(adm).execute(pool).await.unwrap();
    let salle = ent
        .examens_salle_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            NouvelleSalle {
                salle_id,
                capacite_utile: Some(10),
                a_part: false,
                responsable_user_id: None,
            },
        )
        .await
        .unwrap();
    ent.examens_placement_appliquer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    let cands = ent
        .examens_candidats_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert_eq!(cands.len(), 2);

    // Droits : seule la gestion ouvre, répartit, suit et lève.
    for (u, r) in [(cpe, "cpe"), (par, "parent"), (prof, "prof")] {
        assert!(
            interdit(ent.examens_copies_ouvrir_for_actor(etab, u, r, ep).await),
            "{r}"
        );
        assert!(
            interdit(ent.examens_copies_for_actor(etab, u, r, ep).await),
            "{r}"
        );
        assert!(
            interdit(
                ent.examens_copies_repartir_for_actor(etab, u, r, ep, vec![prof])
                    .await
            ),
            "{r}"
        );
        assert!(
            interdit(ent.examens_anonymat_lever_for_actor(etab, u, r, ep).await),
            "{r}"
        );
    }
    assert!(interdit(
        ent.examens_mes_copies_for_actor(etab, par, "parent", ep)
            .await
    ));

    // Aucune copie tant qu'aucune n'est rendue ; puis deux rendues.
    assert_eq!(
        ent.examens_copies_ouvrir_for_actor(etab, adm, "administratif", ep)
            .await
            .unwrap(),
        0
    );
    for c in &cands {
        ent.examens_emarger_for_actor(
            etab,
            adm,
            "administratif",
            c.id,
            Emargement {
                statut: "present".into(),
                heure: None,
            },
        )
        .await
        .unwrap();
        ent.examens_sortie_for_actor(
            etab,
            adm,
            "administratif",
            c.id,
            Sortie {
                heure: None,
                copie_rendue: true,
                abandon: false,
            },
        )
        .await
        .unwrap();
    }
    assert_eq!(
        ent.examens_copies_ouvrir_for_actor(etab, adm, "administratif", ep)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        ent.examens_copies_ouvrir_for_actor(etab, adm, "administratif", ep)
            .await
            .unwrap(),
        0,
        "idempotent"
    );
    let comptage = ent
        .examens_copies_comptage_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert!(comptage
        .iter()
        .any(|c| c.salle_epreuve_id == salle && c.presents == 2 && c.copies == 2));

    // Anonymat : numéros à six chiffres distincts, aucune identité, même pour la gestion.
    let l = ent
        .examens_copies_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert!(l.iter().all(|c| c.eleve_id.is_none()
        && c.numero_anonyme.as_deref().is_some_and(|n| n.len() == 6)
        && c.etat == "rendue"));
    assert_ne!(l[0].numero_anonyme, l[1].numero_anonyme);
    assert!(
        conflit(
            ent.examens_anonymat_lever_for_actor(etab, adm, "administratif", ep)
                .await
        ),
        "copies non corrigées"
    );

    // Répartition : un correcteur non membre du personnel est refusé ; deux correcteurs se partagent équitablement.
    assert!(refus(
        ent.examens_copies_repartir_for_actor(etab, adm, "administratif", ep, vec![par])
            .await
    ));
    assert!(refus(
        ent.examens_copies_repartir_for_actor(etab, adm, "administratif", ep, vec![])
            .await
    ));
    assert_eq!(
        ent.examens_copies_repartir_for_actor(etab, adm, "administratif", ep, vec![prof, cpe])
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        ent.examens_copies_repartir_for_actor(etab, adm, "administratif", ep, vec![prof, cpe])
            .await
            .unwrap(),
        0
    );
    let l_avant: Vec<(Uuid, Option<Uuid>)> = ent
        .examens_copies_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap()
        .iter()
        .map(|c| (c.id, c.correcteur_id))
        .collect();
    // Règle « pas ses propres élèves » : le professeur ne reçoit pas la copie d'un élève à qui il enseigne.
    let regle = |v: bool| {
        sqlx::query("INSERT INTO ent_exa_regle (etablissement_id, correction_propres_eleves) VALUES ($1, $2) ON CONFLICT (etablissement_id) DO UPDATE SET correction_propres_eleves = $2").bind(etab).bind(v).execute(pool)
    };
    regle(false).await.unwrap();
    let mut refusees = 0;
    for c in ent
        .examens_copies_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap()
    {
        if refus(
            ent.examens_copie_reaffecter_for_actor(etab, adm, "administratif", c.id, prof)
                .await,
        ) {
            refusees += 1;
        }
    }
    assert!(refusees >= 1, "au moins un des deux élèves est le sien");
    regle(true).await.unwrap();
    for c in ent
        .examens_copies_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap()
    {
        if l_avant
            .iter()
            .any(|(id, qui)| *id == c.id && *qui != c.correcteur_id)
        {
            let avant = l_avant
                .iter()
                .find(|x| x.0 == c.id)
                .and_then(|x| x.1)
                .unwrap();
            ent.examens_copie_reaffecter_for_actor(etab, adm, "administratif", c.id, avant)
                .await
                .unwrap();
        }
    }
    let mienne = ent
        .examens_mes_copies_for_actor(etab, prof, "prof", ep)
        .await
        .unwrap();
    let sienne = ent
        .examens_mes_copies_for_actor(etab, cpe, "cpe", ep)
        .await
        .unwrap();
    assert_eq!((mienne.len(), sienne.len()), (1, 1));
    assert!(
        mienne[0].eleve_id.is_none(),
        "le correcteur ne voit pas l'élève"
    );
    assert!(mienne[0].numero_anonyme.is_some());
    assert!(ent
        .examens_mes_copies_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap()
        .is_empty());

    // Correction : seul le correcteur désigné déclare ; réaffectation tant que non corrigée.
    let (cm, cs) = (mienne[0].id, sienne[0].id);
    assert!(
        interdit(ent.examens_copie_corrigee_for_actor(etab, cpe, cm).await),
        "pas la copie d'un autre"
    );
    assert!(interdit(
        ent.examens_copie_corrigee_for_actor(etab, par, cm).await
    ));
    ent.examens_copie_reaffecter_for_actor(etab, adm, "administratif", cs, prof)
        .await
        .unwrap();
    assert!(refus(
        ent.examens_copie_reaffecter_for_actor(etab, adm, "administratif", cs, par)
            .await
    ));
    ent.examens_copie_corrigee_for_actor(etab, prof, cm)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_copie_corrigee_for_actor(etab, prof, cm).await
    ));
    assert!(
        conflit(
            ent.examens_copie_reaffecter_for_actor(etab, adm, "administratif", cm, cpe)
                .await
        ),
        "corrigée : plus de réaffectation"
    );
    assert!(
        conflit(
            ent.examens_anonymat_lever_for_actor(etab, adm, "administratif", ep)
                .await
        ),
        "il reste une copie à corriger"
    );
    ent.examens_copie_corrigee_for_actor(etab, prof, cs)
        .await
        .unwrap();

    // Copie perdue : définitive ; puis levée de l'anonymat, une fois, qui montre les identités.
    ent.examens_copie_perdue_for_actor(etab, adm, "administratif", cs)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_copie_perdue_for_actor(etab, adm, "administratif", cs)
            .await
    ));
    assert!(sqlx::query("DELETE FROM ent_exa_copie")
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_exa_copie SET numero_anonyme = '000000' WHERE id = $1")
            .bind(cm)
            .execute(pool)
            .await
            .is_err(),
        "numéro figé"
    );
    ent.examens_anonymat_lever_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_anonymat_lever_for_actor(etab, adm, "administratif", ep)
            .await
    ));
    let l = ent
        .examens_copies_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert!(
        l.iter().all(|c| c.eleve_id.is_some()),
        "identités visibles après la levée"
    );
    assert!(ent
        .examens_mes_copies_for_actor(etab, prof, "prof", ep)
        .await
        .unwrap()
        .iter()
        .all(|c| c.eleve_id.is_some()));
}

#[tokio::test]
async fn ex8_evaluations_de_l_epreuve_au_21() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, dir, lea) = (
        cast.administratif.user_id,
        cast.direction.user_id,
        cast.eleve_lea_id,
    );
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let (annee, debut_an, fin_an): (Uuid, NaiveDate, NaiveDate) = sqlx::query_as("SELECT id, date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let midi = DateTime::<Utc>::from_naive_utc_and_offset(jour.and_hms_opt(11, 0, 0).unwrap(), Utc);
    let (matiere, cours) = (Uuid::new_v4(), Uuid::new_v4());
    let code = format!("X{}", &matiere.simple().to_string()[..7]);
    sqlx::query(
        "INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, $3)",
    )
    .bind(matiere)
    .bind(etab)
    .bind(&code)
    .execute(pool)
    .await
    .unwrap();
    let classe: Uuid = sqlx::query_scalar("SELECT classe_id FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL AND date_fin IS NULL LIMIT 1")
        .bind(etab).bind(lea).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_cours (id, etablissement_id, annee_id, libelle, matiere_id, classe_id, ouvert_le) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(cours).bind(etab).bind(annee).bind(&code).bind(matiere).bind(classe).bind(debut_an).execute(pool).await.unwrap();
    let sid = ent
        .examens_session_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleSession {
                annee_id: None,
                nature: "interne".into(),
                gabarit_code: None,
                titre: format!("E-{code}"),
                du: jour.max(debut_an),
                au: jour.min(fin_an).max(jour.max(debut_an)),
                responsable_user_id: None,
                regle_notes: None,
            },
        )
        .await
        .unwrap();
    let ep = ent
        .examens_epreuve_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            NouvelleEpreuve {
                matiere_id: Some(matiere),
                libelle: "Brevet blanc".into(),
                nature: "ecrit".into(),
                debut: midi,
                duree_minutes: 60,
                materiel: None,
                anonymat: Some(false),
            },
        )
        .await
        .unwrap();
    ent.examens_public_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ep,
        CiblePublic {
            niveau_id: None,
            classe_id: None,
            groupe_id: None,
            eleve_id: Some(lea),
        },
    )
    .await
    .unwrap();
    assert!(
        interdit(
            ent.examens_epreuve_evaluations_creer_for_actor(etab, adm, "administratif", ep, 20_000)
                .await
        ),
        "direction seulement"
    );
    let r = ent
        .examens_epreuve_evaluations_creer_for_actor(etab, dir, "direction", ep, 20_000)
        .await
        .unwrap();
    assert_eq!((r.evaluations, r.sans_cours), (1, 0));
    let (n, commune): (i64, Option<Uuid>) = sqlx::query_as("SELECT count(*), min(commune_id::text)::uuid FROM eva_evaluation WHERE etablissement_id = $1 AND cours_id = $2")
        .bind(etab).bind(cours).fetch_one(pool).await.unwrap();
    assert_eq!((n, commune), (1, Some(r.commune_id)));
    let crees: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_metier_event e JOIN eva_evaluation v ON v.id = e.aggregate_id WHERE e.etablissement_id = $1 AND v.cours_id = $2 AND e.type = 'evaluations.creee'")
        .bind(etab).bind(cours).fetch_one(pool).await.unwrap();
    assert_eq!(
        crees, 1,
        "création annoncée comme une évaluation saisie à la main"
    );
    assert!(
        conflit(
            ent.examens_epreuve_evaluations_creer_for_actor(etab, dir, "direction", ep, 20_000)
                .await
        ),
        "une seule fois"
    );
}

#[tokio::test]
async fn ex2_cours_touches_et_neutralisation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, dir, lea) = (
        cast.administratif.user_id,
        cast.direction.user_id,
        cast.eleve_lea_id,
    );
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let (debut_an, fin_an): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let mut jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    jour = (jour + chrono::Duration::days(40)).min(fin_an);
    while chrono::Datelike::weekday(&jour).number_from_monday() > 5 {
        jour -= chrono::Duration::days(1);
    }
    let (classe, code): (Uuid, String) = sqlx::query_as("SELECT c.id, c.code FROM ent_affectation a JOIN ent_classe c ON c.id = a.classe_id WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.date_fin IS NULL LIMIT 1")
        .bind(etab).bind(lea).fetch_one(pool).await.unwrap();
    let t = |h| chrono::NaiveTime::from_hms_opt(h, 0, 0).unwrap();
    let c = ent
        .seed_creneau_du_jour(
            etab,
            &code,
            "EX2",
            cast.prof.user_id,
            jour,
            t(9),
            t(10),
            None,
        )
        .await
        .unwrap();
    // La séance réelle du créneau (la génération de l'emploi du temps la pose en production).
    sqlx::query("INSERT INTO ent_edt_seance (id, etablissement_id, annee_id, creneau_id, jour, classe_id, classe, prof_user_id, matiere_libelle, heure_debut, heure_fin)
                 SELECT gen_random_uuid(), $1, y.id, $2, $3, $4, $5, $6, 'EX2', $7, $8 FROM ent_annee_scolaire y WHERE y.etablissement_id = $1 AND y.courante
                 ON CONFLICT (etablissement_id, creneau_id, jour) DO NOTHING")
        .bind(etab).bind(c.id).bind(jour).bind(classe).bind(&code).bind(cast.prof.user_id).bind(t(9)).bind(t(10)).execute(pool).await.unwrap();
    let sid = ent
        .examens_session_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleSession {
                annee_id: None,
                nature: "interne".into(),
                gabarit_code: None,
                titre: format!("N-{}", &Uuid::new_v4().simple().to_string()[..8]),
                du: jour.max(debut_an),
                au: jour,
                responsable_user_id: None,
                regle_notes: None,
            },
        )
        .await
        .unwrap();
    // 11 h UTC au plus : le matin à Paris, sur le créneau de 9 h à 10 h.
    let debut = DateTime::<Utc>::from_naive_utc_and_offset(jour.and_hms_opt(7, 0, 0).unwrap(), Utc);
    let ep = ent
        .examens_epreuve_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            NouvelleEpreuve {
                matiere_id: None,
                libelle: "Blanc".into(),
                nature: "ecrit".into(),
                debut,
                duree_minutes: 180,
                materiel: None,
                anonymat: Some(false),
            },
        )
        .await
        .unwrap();
    ent.examens_public_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ep,
        CiblePublic {
            niveau_id: None,
            classe_id: Some(classe),
            groupe_id: None,
            eleve_id: None,
        },
    )
    .await
    .unwrap();
    let l = ent
        .examens_seances_touchees_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    let mien = l
        .iter()
        .find(|s| s.classe == code && s.heure_debut == t(9))
        .expect("cours touché");
    assert_eq!(mien.portee, "entiere");
    assert!(
        interdit(
            ent.examens_seances_neutraliser_for_actor(etab, adm, "administratif", ep)
                .await
        ),
        "direction seulement"
    );
    let r = ent
        .examens_seances_neutraliser_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert!(r.neutralisees >= 1, "{r:?} {c:?}");
    let apres = ent
        .examens_seances_touchees_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert!(
        apres.iter().all(|s| s.seance_id != mien.seance_id),
        "plus proposé"
    );
    // Le cours est rétabli : la neutralisation peut être refaite pour de bon.
    let modification: Uuid = sqlx::query_scalar("SELECT id FROM ent_edt_modification WHERE etablissement_id = $1 AND seance_id = $2 AND levee_le IS NULL").bind(etab).bind(mien.seance_id).fetch_one(pool).await.unwrap();
    let direction = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id: dir,
        role: "direction",
    };
    ent.edt_lever_modification(&direction, modification)
        .await
        .unwrap();
    let r = ent
        .examens_seances_neutraliser_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert!(r.neutralisees >= 1, "{r:?}");
    let encore = ent
        .examens_seances_touchees_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert!(
        encore.iter().all(|s| s.seance_id != mien.seance_id),
        "neutralisé une seconde fois"
    );
}
