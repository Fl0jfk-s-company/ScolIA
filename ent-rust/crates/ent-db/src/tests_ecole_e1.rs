//! Socle 50, lot E50-1 : appel par demi-journée, contre la base locale (feature `labo`).

use super::*;
use crate::tests_ecole_e0::{classe, saisie, site};
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Weekday};
use uuid::Uuid;

/// Le lundi le plus récent strictement passé.
fn lundi_passe() -> NaiveDate {
    let mut j = domain_eleve::horloge::jour_paris() - Duration::days(1);
    while j.weekday() != Weekday::Mon {
        j -= Duration::days(1);
    }
    j
}

fn ligne(e: Uuid, statut: &str, motif: Option<&str>, heure: Option<NaiveTime>) -> LigneAppelSaisie {
    LigneAppelSaisie {
        eleve_id: e,
        statut: statut.into(),
        heure_arrivee: heure,
        motif: motif.map(str::to_string),
    }
}

async fn ecole_avec_deux_eleves(ent: &PgEnt, etab: Uuid, a: Uuid, b: Uuid) -> Uuid {
    let s = site(ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();
    let c = classe(ent, etab, s).await;
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_classe WHERE id = $1")
        .bind(c)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    crate::tests_ecole_e0::annee_depuis_2000(ent, annee).await;
    for e in [a, b] {
        sqlx::query(
            "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, '2000-01-01')",
        )
        .bind(etab)
        .bind(annee)
        .bind(e)
        .bind(c)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    c
}

#[tokio::test]
async fn appel_cycle_complet_droits_cloture_reouverture_et_journal() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let c = ecole_avec_deux_eleves(&ent, etab, lea, tom).await;
    let user = Uuid::new_v4();
    let lundi = lundi_passe();

    // Droits : ni un professeur seul (appel.faire) ni une famille n'ouvrent l'appel d'une classe quelconque.
    for r in ["prof", "parent", "eleve"] {
        assert!(
            matches!(
                ent.ecole_appel_ouvrir_for_actor(etab, r, user, c, lundi, "matin")
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
    }
    // Refus : demi-journée inconnue, jour à venir, mercredi (pas classe), site sans profil.
    assert!(ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, lundi, "soir")
        .await
        .is_err());
    let demain = domain_eleve::horloge::jour_paris() + Duration::days(1);
    assert!(ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, demain, "matin")
        .await
        .is_err());
    assert!(ent
        .ecole_appel_ouvrir_for_actor(
            etab,
            "direction",
            user,
            c,
            lundi + Duration::days(2),
            "matin"
        )
        .await
        .is_err());

    // Ouverture idempotente : même séance, deux élèves attendus.
    let a1 = ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, lundi, "matin")
        .await
        .unwrap();
    let a2 = ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, lundi, "matin")
        .await
        .unwrap();
    assert_eq!(a1.id, a2.id);
    assert!(a1.attendus.contains(&lea) && a1.attendus.contains(&tom));
    let appel = a1.id;

    // Clôture refusée tant qu'il manque une ligne.
    ent.ecole_appel_saisir_for_actor(
        etab,
        "direction",
        user,
        appel,
        &[ligne(lea, "present", None, None)],
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.ecole_appel_cloturer_for_actor(etab, "direction", user, appel)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Lignes incohérentes refusées : retard sans heure, motif sur un présent, motif libre, élève étranger à la classe.
    for mauvaise in [
        ligne(tom, "retard", None, None),
        ligne(tom, "present", Some("maladie"), None),
        ligne(tom, "absent", Some("il avait la grippe"), None),
        ligne(Uuid::new_v4(), "absent", None, None),
    ] {
        assert!(ent
            .ecole_appel_saisir_for_actor(etab, "direction", user, appel, &[mauvaise])
            .await
            .is_err());
    }
    // Absent sans motif (inconnu), puis correction en retard avant clôture.
    ent.ecole_appel_saisir_for_actor(
        etab,
        "direction",
        user,
        appel,
        &[ligne(tom, "absent", None, None)],
    )
    .await
    .unwrap();
    let ap = ent
        .ecole_appel_saisir_for_actor(
            etab,
            "direction",
            user,
            appel,
            &[ligne(
                tom,
                "retard",
                Some("transport"),
                NaiveTime::from_hms_opt(9, 5, 0),
            )],
        )
        .await
        .unwrap();
    assert_eq!(ap.lignes.len(), 2);
    let cl = ent
        .ecole_appel_cloturer_for_actor(etab, "direction", user, appel)
        .await
        .unwrap();
    assert!(cl.cloture);

    // Clôturé : plus de saisie, pas de seconde clôture ; la base refuse aussi sans passer par le service.
    assert!(matches!(
        ent.ecole_appel_saisir_for_actor(
            etab,
            "direction",
            user,
            appel,
            &[ligne(tom, "absent", None, None)]
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(matches!(
        ent.ecole_appel_cloturer_for_actor(etab, "direction", user, appel)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let r = sqlx::query("UPDATE ent_ecole_appel_ligne SET statut = 'absent', heure_arrivee = NULL WHERE appel_id = $1").bind(appel).execute(ent.pool_verif()).await;
    assert!(r.is_err(), "ligne d'un appel clôturé");
    assert!(sqlx::query("DELETE FROM ent_ecole_appel WHERE id = $1")
        .bind(appel)
        .execute(ent.pool_verif())
        .await
        .is_err());

    // Réouverture : motif codé obligatoire, droit de correction, journal en ajout seul.
    assert!(ent
        .ecole_appel_rouvrir_for_actor(etab, "prof", user, appel, "erreur_saisie")
        .await
        .is_err());
    assert!(ent
        .ecole_appel_rouvrir_for_actor(etab, "direction", user, appel, "parce que")
        .await
        .is_err());
    let ro = ent
        .ecole_appel_rouvrir_for_actor(etab, "direction", user, appel, "erreur_saisie")
        .await
        .unwrap();
    assert!(!ro.cloture);
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_ecole_appel_journal WHERE appel_id = $1")
            .bind(appel)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 3, "ouverture, clôture, réouverture");
    assert!(
        sqlx::query("UPDATE ent_ecole_appel_journal SET motif = NULL WHERE appel_id = $1")
            .bind(appel)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_ecole_appel_journal WHERE appel_id = $1")
            .bind(appel)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

/// Deux clôtures envoyées en même temps (double appui) : une seule passe, l'autre dit que l'appel est déjà clôturé.
#[tokio::test]
async fn double_cloture_simultanee_une_seule_passe() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let c = ecole_avec_deux_eleves(&ent, etab, lea, tom).await;
    let user = Uuid::new_v4();
    let a = ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, lundi_passe(), "matin")
        .await
        .unwrap();
    ent.ecole_appel_saisir_for_actor(
        etab,
        "direction",
        user,
        a.id,
        &[
            ligne(lea, "absent", None, None),
            ligne(tom, "present", None, None),
        ],
    )
    .await
    .unwrap();
    let (x, y) = tokio::join!(
        ent.ecole_appel_cloturer_for_actor(etab, "direction", user, a.id),
        ent.ecole_appel_cloturer_for_actor(etab, "direction", user, a.id),
    );
    assert_eq!([x.is_ok(), y.is_ok()].iter().filter(|o| **o).count(), 1);
    let clotures: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ecole_appel_journal WHERE appel_id = $1 AND action = 'cloture'",
    )
    .bind(a.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(clotures, 1);
}

#[tokio::test]
async fn compteur_d_absences_non_justifiees_et_seuil() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let c = ecole_avec_deux_eleves(&ent, etab, lea, tom).await;
    // Seuil de 2 pour que le test reste court.
    let s: Uuid = sqlx::query_scalar("SELECT site_id FROM ent_classe WHERE id = $1")
        .bind(c)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let mut p = saisie(s, "elementaire");
    p.seuil_signalement = Some(2);
    ent.ecole_profil_poser_for_actor(etab, "direction", p)
        .await
        .unwrap();
    let user = Uuid::new_v4();
    let lundi = lundi_passe();

    // Lundi matin : Léa absente sans motif ; lundi après-midi : Léa absente pour maladie ; mardi matin : Léa absente (autre).
    let mut apps = Vec::new();
    for (jour, dj, motif) in [
        (lundi, "matin", None),
        (lundi, "apres_midi", Some("maladie")),
        (lundi + Duration::days(1), "matin", Some("autre")),
    ] {
        let a = ent
            .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, jour, dj)
            .await
            .unwrap();
        ent.ecole_appel_saisir_for_actor(
            etab,
            "direction",
            user,
            a.id,
            &[
                ligne(lea, "absent", motif, None),
                ligne(tom, "present", None, None),
            ],
        )
        .await
        .unwrap();
        apps.push(a.id);
    }
    // Rien ne compte tant que les appels ne sont pas clôturés.
    let avant = ent
        .ecole_absences_compter(etab, "direction", lea, lundi)
        .await
        .unwrap();
    assert_eq!(avant.non_justifiees, 0);
    for a in &apps {
        ent.ecole_appel_cloturer_for_actor(etab, "direction", user, *a)
            .await
            .unwrap();
    }
    let apres = ent
        .ecole_absences_compter(etab, "direction", lea, lundi)
        .await
        .unwrap();
    // Une absence sans motif et une « autre » comptent ; la maladie non. Les deux jours sont dans le même mois
    // ou, à cheval sur deux mois, au moins l'un d'eux est compté : on compare au calcul sur la période.
    let (d, f) = (apres.debut, apres.fin);
    let attendu = [(lundi, true), (lundi + Duration::days(1), true)]
        .iter()
        .filter(|(j, _)| *j >= d && *j <= f)
        .count();
    assert_eq!(apres.non_justifiees, attendu);
    assert_eq!(apres.seuil, 2);
    assert_eq!(apres.seuil_atteint, attendu >= 2);
    // Tom, toujours présent : zéro. Une famille ne lit pas ce compteur.
    assert_eq!(
        ent.ecole_absences_compter(etab, "direction", tom, lundi)
            .await
            .unwrap()
            .non_justifiees,
        0
    );
    assert!(matches!(
        ent.ecole_absences_compter(etab, "parent", lea, lundi).await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn un_eleve_sorti_dont_l_affectation_reste_ouverte_n_est_pas_attendu() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let c = ecole_avec_deux_eleves(&ent, etab, lea, tom).await;
    let (user, lundi) = (Uuid::new_v4(), lundi_passe());
    sqlx::query("UPDATE ent_eleve SET date_sortie = $2 WHERE id = $1")
        .bind(tom)
        .bind(lundi)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    let a = ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, lundi, "matin")
        .await
        .unwrap();
    assert!(a.attendus.contains(&lea) && !a.attendus.contains(&tom));
    ent.ecole_appel_saisir_for_actor(
        etab,
        "direction",
        user,
        a.id,
        &[ligne(lea, "present", None, None)],
    )
    .await
    .unwrap();
    assert!(
        ent.ecole_appel_cloturer_for_actor(etab, "direction", user, a.id)
            .await
            .unwrap()
            .cloture
    );
}

#[tokio::test]
async fn la_famille_voit_les_absences_de_l_ecole_et_une_correction_les_retire() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let c = ecole_avec_deux_eleves(&ent, etab, lea, tom).await;
    let (user, lundi) = (cast.cpe.user_id, lundi_passe());
    let parent = cast.parent_lea.user_id;

    let mut appels = Vec::new();
    for dj in ["matin", "apres_midi"] {
        let a = ent
            .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, lundi, dj)
            .await
            .unwrap();
        ent.ecole_appel_saisir_for_actor(
            etab,
            "direction",
            user,
            a.id,
            &[
                ligne(lea, "absent", None, None),
                ligne(tom, "retard", None, NaiveTime::from_hms_opt(9, 5, 0)),
            ],
        )
        .await
        .unwrap();
        ent.ecole_appel_cloturer_for_actor(etab, "direction", user, a.id)
            .await
            .unwrap();
        appels.push(a.id);
    }

    // Matin et après-midi d'un même jour : un seul épisode, à justifier, que seule la famille de Léa voit.
    let vue = ent
        .episodes_famille_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap();
    assert_eq!(vue.len(), 1, "{vue:?}");
    assert!(vue[0].a_justifier);
    let demi: Vec<(String, String)> = sqlx::query_as(
        "SELECT kind, periode FROM ent_asd_absence_seance WHERE eleve_id = $1 ORDER BY periode DESC",
    )
    .bind(lea)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        demi,
        [
            ("demi_journee".into(), "matin".into()),
            ("demi_journee".into(), "apres_midi".into())
        ]
    );
    assert!(ent
        .episodes_famille_for_actor(etab, cast.parent_tom.user_id, "parent", lea)
        .await
        .is_err());
    let retards: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_retard WHERE eleve_id = $1")
        .bind(tom)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(retards, 2);
    assert_eq!(
        ent.ecole_absences_compter(etab, "direction", lea, lundi)
            .await
            .unwrap()
            .non_justifiees,
        2
    );

    // Erreur de saisie : les deux demi-journées repassent en présent, et Tom à l'heure le matin.
    for (i, appel) in appels.iter().enumerate() {
        ent.ecole_appel_rouvrir_for_actor(etab, "direction", user, *appel, "erreur_saisie")
            .await
            .unwrap();
        ent.ecole_appel_saisir_for_actor(
            etab,
            "direction",
            user,
            *appel,
            &[
                ligne(lea, "present", None, None),
                ligne(tom, "present", None, None),
            ],
        )
        .await
        .unwrap();
        ent.ecole_appel_cloturer_for_actor(etab, "direction", user, *appel)
            .await
            .unwrap();
        let reste = ent
            .episodes_famille_for_actor(etab, parent, "parent", lea)
            .await
            .unwrap()
            .len();
        assert_eq!(
            reste,
            1 - i,
            "l'épisode reste tant qu'une demi-journée est absente"
        );
    }
    let statuts: Vec<String> =
        sqlx::query_scalar("SELECT statut FROM ent_absence WHERE eleve_id = $1 AND debut = $2")
            .bind(lea)
            .bind(lundi)
            .fetch_all(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(statuts, ["annulee_present"]);
    let retards: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_retard WHERE eleve_id = $1")
        .bind(tom)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(retards, 0);
    assert_eq!(
        ent.ecole_absences_compter(etab, "direction", lea, lundi)
            .await
            .unwrap()
            .non_justifiees,
        0
    );
}

#[tokio::test]
async fn une_absence_d_ecole_expliquee_annoncee_apres_coup_puis_corrigee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let c = ecole_avec_deux_eleves(&ent, etab, lea, tom).await;
    let (user, lundi) = (cast.cpe.user_id, lundi_passe());
    let a = ent
        .ecole_appel_ouvrir_for_actor(etab, "direction", user, c, lundi, "matin")
        .await
        .unwrap()
        .id;
    let cloturer = |statut: &'static str, motif: Option<&'static str>| {
        let ent = &ent;
        async move {
            let lignes = [
                ligne(lea, statut, motif, None),
                ligne(tom, "present", None, None),
            ];
            ent.ecole_appel_saisir_for_actor(etab, "direction", user, a, &lignes)
                .await
                .unwrap();
            ent.ecole_appel_cloturer_for_actor(etab, "direction", user, a)
                .await
                .unwrap();
        }
    };
    let rouvrir = || async {
        ent.ecole_appel_rouvrir_for_actor(etab, "direction", user, a, "information_tardive")
            .await
            .unwrap()
    };
    let sans_nouvelles = || async {
        let f = ent
            .file_du_matin_for_actor(etab, user, "cpe", Some(lundi), chrono::Utc::now())
            .await
            .unwrap();
        f.entrees
            .iter()
            .any(|x| x.eleve_id == Some(lea) && x.categorie == "sans_nouvelles")
    };
    let nature = || async {
        sqlx::query_scalar::<_, Option<String>>("SELECT nature_code FROM ent_asd_absence WHERE etablissement_id = $1 AND eleve_id = $2 AND etat <> 'retire'")
            .bind(etab)
            .bind(lea)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
    };

    // Sans motif : l'école est sans nouvelles, comme au second degré.
    cloturer("absent", None).await;
    assert!(sans_nouvelles().await);
    assert_eq!(nature().await, None);

    // La famille téléphone après l'appel : la demi-journée constatée devient « prévenue ».
    ent.declarer_absence_accueil(
        user,
        "cpe",
        crate::DeclarerAbsence {
            etablissement_id: etab,
            eleve_id: lea,
            debut_jour: lundi,
            debut_heure: None,
            fin_jour: lundi,
            fin_heure: None,
            motif: "maladie".into(),
            commentaire: None,
            declarant_nom: Some("Mme Granger".into()),
            declarant_qualite: Some("mère".into()),
            piece_document_id: None,
        },
    )
    .await
    .unwrap();
    let prevenue: bool = sqlx::query_scalar("SELECT prevenue FROM ent_absence_seance WHERE etablissement_id = $1 AND appel_id = $2 AND eleve_id = $3")
        .bind(etab)
        .bind(a)
        .bind(lea)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(prevenue);

    // Le motif ajouté à une nouvelle clôture suit l'épisode : plus de relance ni de « sans nouvelles ».
    rouvrir().await;
    cloturer("absent", Some("maladie")).await;
    assert_eq!(nature().await.as_deref(), Some("maladie_enfant"));
    assert!(!sans_nouvelles().await);

    // Corrigée alors qu'elle était déjà justifiée : annulée, et l'événement qui ferme « justifier l'absence » part.
    sqlx::query("UPDATE ent_absence SET statut = 'justifiee' WHERE etablissement_id = $1 AND eleve_id = $2 AND debut = $3")
        .bind(etab)
        .bind(lea)
        .bind(lundi)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    rouvrir().await;
    cloturer("present", None).await;
    let (statut, evts): (String, i64) = sqlx::query_as(
        "SELECT a.statut, (SELECT count(*) FROM ent_outbox o WHERE o.etablissement_id = a.etablissement_id
                              AND o.aggregate_id = a.id AND o.type = 'eleve.absence_annulee_present')
           FROM ent_absence a WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.debut = $3",
    )
    .bind(etab)
    .bind(lea)
    .bind(lundi)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((statut.as_str(), evts), ("annulee_present", 1));
}
