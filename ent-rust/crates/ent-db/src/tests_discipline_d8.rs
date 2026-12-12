//! Socle 13, lot D8 : suivi éducatif, mesures éducatives et commission éducative, éprouvés contre PostgreSQL (labo).
//!
//! Un suivi s'ouvre pour un élève (un seul à la fois), avec son référent et son équipe ; chaque entrée a sa
//! visibilité : le texte « CPE » n'est lu que par son auteur et les CPE (la direction sur motif tracé), l'équipe lit
//! le reste, la famille ne lit que ce qui est rédigé pour elle et ses engagements, un professeur ne voit qu'une
//! pastille. Les mesures éducatives se rattachent à une origine du même élève et se terminent par un bilan. La
//! commission éducative se compose (président, un personnel, un parent), reçoit les cas proposés puis saisis par la
//! direction, reçoit chaque famille à son horaire, examine les cas un par un et prévoit des mesures ; elle ne
//! sanctionne jamais. Les dossiers de l'ancienne commission se requalifient sans reprendre ni décision ni points.
//! Chaque test travaille dans un **établissement supplémentaire** ; une séance passée est posée en contournant les
//! déclencheurs (`session_replication_role`), faute d'horloge de test.

use super::*;
use crate::discipline_d8::{
    AjouterEntree, ExaminerCas, GesteMesureCmd, MesureProposee, OuvrirSuivi, PrevoirMesure,
};
use chrono::{Duration, Utc};
use ent_auth::Action;
use ent_discipline::{
    MotifCommission, MotifLectureConfidentielle, MotifSuivi, NatureEntreeSuivi, NatureMesure,
    OrigineMesure, QualiteCommission, SignataireEngagement, VisibiliteSuivi,
};
use uuid::Uuid;

async fn labo() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_brain_p0();
    })
    .await;
    Some(ent)
}

fn refuse<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(_, _)))
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

async fn compter(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str, nom: &str) -> Uuid {
    let user = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at)
         VALUES ($1, $2, 'x', $3, now(), now())",
    )
    .bind(user)
    .bind(format!("d8-{user}@labo.invalid"))
    .bind(nom)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, $3, now())")
        .bind(user)
        .bind(etab)
        .bind(role)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    user
}

fn entree(
    nature: NatureEntreeSuivi,
    visibilite: VisibiliteSuivi,
    texte: &str,
    jour: chrono::NaiveDate,
) -> AjouterEntree {
    AjouterEntree {
        nature,
        tenue_le: jour,
        visibilite,
        texte: texte.into(),
        presents: None,
    }
}

// ─── T1. Suivi éducatif : équipe, visibilités, engagement, mesures, clôture ───────────────────────────────────

#[tokio::test]
async fn d8_suivi_educatif() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let prof = (cast.prof.user_id, "prof");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Catalogue des mesures : paramétrage, pas de doublon.
    assert!(interdit(
        ent.discipline_creer_mesure_type_for_actor(
            etab,
            prof.0,
            prof.1,
            NatureMesure::Accompagnement,
            "Tutorat",
            1
        )
        .await
    ));
    let tutorat = ent
        .discipline_creer_mesure_type_for_actor(
            etab,
            dir.0,
            dir.1,
            NatureMesure::Accompagnement,
            "Tutorat par un adulte",
            1,
        )
        .await
        .expect("type");
    assert!(
        refuse(
            ent.discipline_creer_mesure_type_for_actor(
                etab,
                dir.0,
                dir.1,
                NatureMesure::Prevention,
                "tutorat par un adulte",
                2
            )
            .await
        ),
        "doublon"
    );
    let fiche = ent
        .discipline_creer_mesure_type_for_actor(
            etab,
            dir.0,
            dir.1,
            NatureMesure::Prevention,
            "Fiche de suivi",
            2,
        )
        .await
        .unwrap();

    // Ouverture : le professeur ne l'ouvre pas ; bilan hors délai ; référent non personnel refusés.
    let ouvrir = |referent, bilan, equipe: Vec<Uuid>| OuvrirSuivi {
        eleve_id: lea,
        motif: MotifSuivi::Comportement,
        objectifs: "Retrouver une attitude apaisée en classe et dans la cour.".into(),
        referent_user_id: referent,
        bilan_prevu_le: bilan,
        equipe,
    };
    assert!(interdit(
        ent.discipline_ouvrir_suivi_for_actor(
            etab,
            prof.0,
            prof.1,
            ouvrir(cpe.0, jour + Duration::days(30), vec![])
        )
        .await
    ));
    assert!(refuse(
        ent.discipline_ouvrir_suivi_for_actor(etab, cpe.0, cpe.1, ouvrir(cpe.0, jour, vec![]))
            .await
    ));
    assert!(
        refuse(
            ent.discipline_ouvrir_suivi_for_actor(
                etab,
                cpe.0,
                cpe.1,
                ouvrir(cast.parent_lea.user_id, jour + Duration::days(30), vec![])
            )
            .await
        ),
        "un parent n'est pas référent"
    );
    let prof_b = compte(&ent, etab, "prof", "Prof B").await;
    let d = ent
        .discipline_ouvrir_suivi_for_actor(
            etab,
            cpe.0,
            cpe.1,
            ouvrir(cpe.0, jour + Duration::days(30), vec![prof.0]),
        )
        .await
        .expect("suivi");
    let s = d.suivi.id;
    assert!(d.suivi.numero.starts_with("SUI-"));
    assert_eq!(d.equipe.len(), 1);
    assert!(
        refuse(
            ent.discipline_ouvrir_suivi_for_actor(
                etab,
                cpe.0,
                cpe.1,
                ouvrir(cpe.0, jour + Duration::days(30), vec![])
            )
            .await
        ),
        "un seul suivi ouvert"
    );
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.suivi_ouvert'", s).await, 1);

    // Entrées : la CPE écrit pour elle, le professeur de l'équipe pour l'équipe ; un professeur hors équipe n'écrit pas.
    ent.discipline_suivi_ajouter_entree_for_actor(
        etab,
        cpe.0,
        cpe.1,
        s,
        entree(
            NatureEntreeSuivi::Entretien,
            VisibiliteSuivi::Cpe,
            "Entretien : situation familiale difficile évoquée.",
            jour,
        ),
    )
    .await
    .expect("entrée CPE");
    assert!(
        refuse(
            ent.discipline_suivi_ajouter_entree_for_actor(
                etab,
                prof.0,
                prof.1,
                s,
                entree(
                    NatureEntreeSuivi::Observation,
                    VisibiliteSuivi::Cpe,
                    "x",
                    jour
                )
            )
            .await
        ),
        "« CPE » réservé aux CPE"
    );
    let obs = ent
        .discipline_suivi_ajouter_entree_for_actor(
            etab,
            prof.0,
            prof.1,
            s,
            entree(
                NatureEntreeSuivi::Observation,
                VisibiliteSuivi::Equipe,
                "Plus calme cette semaine en mathématiques.",
                jour,
            ),
        )
        .await
        .expect("entrée équipe");
    assert!(interdit(
        ent.discipline_suivi_ajouter_entree_for_actor(
            etab,
            prof_b,
            "prof",
            s,
            entree(
                NatureEntreeSuivi::Observation,
                VisibiliteSuivi::Equipe,
                "x",
                jour
            )
        )
        .await
    ));
    assert!(
        refuse(
            ent.discipline_suivi_ajouter_entree_for_actor(
                etab,
                cpe.0,
                cpe.1,
                s,
                entree(
                    NatureEntreeSuivi::Point,
                    VisibiliteSuivi::Equipe,
                    "x",
                    jour + Duration::days(1)
                )
            )
            .await
        ),
        "date future"
    );
    assert!(
        refuse(
            ent.discipline_suivi_ajouter_entree_for_actor(
                etab,
                cpe.0,
                cpe.1,
                s,
                entree(
                    NatureEntreeSuivi::Engagement,
                    VisibiliteSuivi::Equipe,
                    "x",
                    jour
                )
            )
            .await
        ),
        "engagement : famille"
    );
    assert!(
        refuse(
            ent.discipline_suivi_ajouter_entree_for_actor(
                etab,
                cpe.0,
                cpe.1,
                s,
                entree(NatureEntreeSuivi::Bilan, VisibiliteSuivi::Equipe, "x", jour)
            )
            .await
        ),
        "le bilan se pose à la clôture"
    );
    let eng = ent
        .discipline_suivi_ajouter_entree_for_actor(
            etab,
            cpe.0,
            cpe.1,
            s,
            entree(
                NatureEntreeSuivi::Engagement,
                VisibiliteSuivi::Famille,
                "Je m'engage à respecter les adultes et mes camarades.",
                jour,
            ),
        )
        .await
        .expect("engagement");
    assert!(eng.texte.contains("n'est pas une sanction"));

    // Lecture : la CPE lit tout ; le professeur ne lit pas le texte « CPE » (il sait qu'il existe) ; la direction sur
    // motif seulement, tracé ; un professeur hors équipe n'y accède pas.
    let l_cpe = ent
        .discipline_suivi_for_actor(etab, cpe.0, cpe.1, s, None)
        .await
        .unwrap();
    assert_eq!((l_cpe.entrees.len(), l_cpe.entrees_non_lues), (3, 0));
    let l_prof = ent
        .discipline_suivi_for_actor(etab, prof.0, prof.1, s, None)
        .await
        .unwrap();
    assert_eq!((l_prof.entrees.len(), l_prof.entrees_non_lues), (2, 1));
    assert!(!serde_json::to_string(&l_prof)
        .unwrap()
        .contains("situation familiale"));
    assert!(interdit(
        ent.discipline_suivi_for_actor(etab, prof_b, "prof", s, None)
            .await
    ));
    assert!(interdit(
        ent.discipline_suivi_for_actor(
            etab,
            prof.0,
            prof.1,
            s,
            Some(MotifLectureConfidentielle::ProtectionEleve)
        )
        .await
    ));
    let l_dir = ent
        .discipline_suivi_for_actor(etab, dir.0, dir.1, s, None)
        .await
        .unwrap();
    assert_eq!(l_dir.entrees_non_lues, 1);
    let l_dir = ent
        .discipline_suivi_for_actor(
            etab,
            dir.0,
            dir.1,
            s,
            Some(MotifLectureConfidentielle::ContinuiteSuivi),
        )
        .await
        .unwrap();
    assert_eq!(l_dir.entrees_non_lues, 0);
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_dis_journal WHERE objet_id = $1 AND action = 'lecture_confidentielle'", s).await, 1);
    // Contre-revue D8 (M3) : l'administrateur, même s'il gère les suivis, ne lit pas le texte « CPE » (pas même sur
    // motif) : seule la direction le peut.
    let admin = (cast.admin.user_id, "admin");
    assert!(interdit(
        ent.discipline_suivi_for_actor(
            etab,
            admin.0,
            admin.1,
            s,
            Some(MotifLectureConfidentielle::ContinuiteSuivi)
        )
        .await
    ));
    let l_admin = ent
        .discipline_suivi_for_actor(etab, admin.0, admin.1, s, None)
        .await
        .unwrap();
    assert_eq!(
        l_admin.entrees_non_lues, 1,
        "le texte CPE reste fermé à l'administrateur"
    );

    // Pastille : un professeur qui suit l'élève voit « en cours » et le référent, jamais le contenu.
    if ent
        .autoriser_eleve(etab, prof_b, "prof", Action::DisciplineObserver, lea)
        .await
        .unwrap()
    {
        let p = ent
            .discipline_suivi_pastille_for_actor(etab, prof_b, "prof", lea)
            .await
            .unwrap();
        assert!(p.en_cours);
    } else {
        assert!(interdit(
            ent.discipline_suivi_pastille_for_actor(etab, prof_b, "prof", lea)
                .await
        ));
    }
    assert!(interdit(
        ent.discipline_suivi_pastille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
            .await
    ));

    // Engagement : signé par l'élève puis un représentant, une fois chacun ; une observation ne se signe pas.
    assert!(refuse(
        ent.discipline_signer_engagement_for_actor(
            etab,
            cpe.0,
            cpe.1,
            obs.id,
            SignataireEngagement::Eleve,
            jour
        )
        .await
    ));
    assert!(refuse(
        ent.discipline_signer_engagement_for_actor(
            etab,
            cpe.0,
            cpe.1,
            eng.id,
            SignataireEngagement::Eleve,
            jour + Duration::days(1)
        )
        .await
    ));
    ent.discipline_signer_engagement_for_actor(
        etab,
        cpe.0,
        cpe.1,
        eng.id,
        SignataireEngagement::Eleve,
        jour,
    )
    .await
    .expect("élève");
    assert!(refuse(
        ent.discipline_signer_engagement_for_actor(
            etab,
            cpe.0,
            cpe.1,
            eng.id,
            SignataireEngagement::Eleve,
            jour
        )
        .await
    ));
    let e = ent
        .discipline_signer_engagement_for_actor(
            etab,
            cpe.0,
            cpe.1,
            eng.id,
            SignataireEngagement::Representant,
            jour,
        )
        .await
        .expect("représentant");
    assert!(e.signe_eleve_le.is_some() && e.signe_representant_le.is_some());

    // Famille : seulement ce qui est rédigé pour elle ; un autre parent, non.
    let fam = ent
        .discipline_suivis_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .expect("famille");
    assert_eq!(fam.len(), 1);
    assert_eq!(fam[0].entrees.len(), 1);
    let json = serde_json::to_string(&fam).unwrap();
    assert!(
        !json.contains("situation familiale")
            && !json.contains("mathématiques")
            && !json.contains("attitude apaisée"),
        "{json}"
    );
    assert!(ent
        .discipline_suivis_famille_for_actor(etab, cast.parent_tom.user_id, "parent", lea)
        .await
        .is_err());

    // Équipe : ajout par le référent ; un membre retiré perd l'accès.
    ent.discipline_suivi_ajouter_membre_for_actor(etab, cpe.0, cpe.1, s, prof_b)
        .await
        .expect("membre");
    assert!(ent
        .discipline_suivi_for_actor(etab, prof_b, "prof", s, None)
        .await
        .is_ok());
    assert!(interdit(
        ent.discipline_suivi_ajouter_membre_for_actor(etab, prof_b, "prof", s, cast.compta.user_id)
            .await
    ));
    ent.discipline_suivi_retirer_membre_for_actor(etab, cpe.0, cpe.1, s, prof_b)
        .await
        .expect("retrait");
    assert!(interdit(
        ent.discipline_suivi_for_actor(etab, prof_b, "prof", s, None)
            .await
    ));

    // Retrait d'une entrée par son auteur : elle disparaît pour tous.
    ent.discipline_suivi_retirer_entree_for_actor(etab, prof.0, prof.1, obs.id, "Erreur d'élève.")
        .await
        .expect("retrait");
    assert_eq!(
        ent.discipline_suivi_for_actor(etab, cpe.0, cpe.1, s, None)
            .await
            .unwrap()
            .entrees
            .len(),
        2
    );

    // Mesures : origine du même élève ; type inactif refusé ; démarrée puis réalisée avec bilan, figée ensuite.
    let mesure = |type_id, origine, origine_id| PrevoirMesure {
        eleve_id: lea,
        type_id,
        origine,
        origine_id,
        precision: Some("Point hebdomadaire avec un adulte référent.".into()),
        responsable_user_id: prof.0,
        debut: jour,
        echeance_bilan: jour + Duration::days(21),
    };
    assert!(
        refuse(
            ent.discipline_prevoir_mesure_for_actor(
                etab,
                cpe.0,
                cpe.1,
                PrevoirMesure {
                    eleve_id: cast.eleve_tom_id,
                    ..mesure(tutorat.id, OrigineMesure::Suivi, s)
                }
            )
            .await
        ),
        "origine d'un autre élève"
    );
    ent.discipline_activer_mesure_type_for_actor(etab, dir.0, dir.1, fiche.id, false)
        .await
        .unwrap();
    assert!(refuse(
        ent.discipline_prevoir_mesure_for_actor(
            etab,
            cpe.0,
            cpe.1,
            mesure(fiche.id, OrigineMesure::Suivi, s)
        )
        .await
    ));
    let m = ent
        .discipline_prevoir_mesure_for_actor(
            etab,
            cpe.0,
            cpe.1,
            mesure(tutorat.id, OrigineMesure::Suivi, s),
        )
        .await
        .expect("mesure");
    assert_eq!(m.etat, "prevue");
    let ech = ent
        .discipline_echeances_educatives_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert!(
        ech.bilans_mesures.iter().all(|x| x.id != m.id),
        "bilan dans trois semaines"
    );
    assert!(interdit(
        ent.discipline_mesure_geste_for_actor(etab, prof_b, "prof", m.id, GesteMesureCmd::Demarrer)
            .await
    ));
    ent.discipline_mesure_geste_for_actor(etab, prof.0, prof.1, m.id, GesteMesureCmd::Demarrer)
        .await
        .expect("responsable");
    let fin = ent
        .discipline_mesure_geste_for_actor(
            etab,
            cpe.0,
            cpe.1,
            m.id,
            GesteMesureCmd::Realiser {
                bilan: "Objectifs atteints, relations apaisées.".into(),
            },
        )
        .await
        .expect("réalisée");
    assert_eq!(fin.etat, "realisee");
    assert!(refuse(
        ent.discipline_mesure_geste_for_actor(
            etab,
            cpe.0,
            cpe.1,
            m.id,
            GesteMesureCmd::Abandonner { motif: "x".into() }
        )
        .await
    ));

    // Clôture : par le référent, avec bilan ; ensuite plus aucune entrée ; l'équipe n'y accède plus.
    assert!(interdit(
        ent.discipline_clore_suivi_for_actor(etab, prof.0, prof.1, s, "Bilan.")
            .await
    ));
    let clos = ent
        .discipline_clore_suivi_for_actor(
            etab,
            cpe.0,
            cpe.1,
            s,
            "Évolution favorable ; suivi clos.",
        )
        .await
        .expect("clôture");
    assert_eq!(clos.etat, "clos");
    assert!(refuse(
        ent.discipline_suivi_ajouter_entree_for_actor(
            etab,
            cpe.0,
            cpe.1,
            s,
            entree(NatureEntreeSuivi::Point, VisibiliteSuivi::Equipe, "x", jour)
        )
        .await
    ));
    assert!(
        interdit(
            ent.discipline_suivi_for_actor(etab, prof.0, prof.1, s, None)
                .await
        ),
        "équipe close"
    );
    assert!(
        sqlx::query("UPDATE ent_dis_suivi SET bilan = 'autre' WHERE id = $1")
            .bind(s)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "suivi clos figé"
    );
    // Un nouveau suivi peut s'ouvrir.
    ent.discipline_ouvrir_suivi_for_actor(
        etab,
        cpe.0,
        cpe.1,
        ouvrir(cpe.0, jour + Duration::days(60), vec![]),
    )
    .await
    .expect("nouveau suivi");
}

// ─── T2. Commission éducative et requalification de l'ancienne commission ─────────────────────────────────────

#[tokio::test]
async fn d8_commission_educative() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let dir = (cast.direction.user_id, "direction");
    let cpe = (cast.cpe.user_id, "cpe");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let tutorat = ent
        .discipline_creer_mesure_type_for_actor(
            etab,
            dir.0,
            dir.1,
            NatureMesure::Accompagnement,
            "Tutorat",
            1,
        )
        .await
        .unwrap();

    // Membres : un parent au titre des parents seulement ; pas de doublon.
    assert!(refuse(
        ent.discipline_ajouter_membre_commission_for_actor(
            etab,
            dir.0,
            dir.1,
            cast.parent_tom.user_id,
            QualiteCommission::Professeur,
            None
        )
        .await
    ));
    ent.discipline_ajouter_membre_commission_for_actor(
        etab,
        dir.0,
        dir.1,
        dir.0,
        QualiteCommission::President,
        None,
    )
    .await
    .unwrap();
    ent.discipline_ajouter_membre_commission_for_actor(
        etab,
        dir.0,
        dir.1,
        cpe.0,
        QualiteCommission::Cpe,
        None,
    )
    .await
    .unwrap();
    assert!(refuse(
        ent.discipline_ajouter_membre_commission_for_actor(
            etab,
            dir.0,
            dir.1,
            cpe.0,
            QualiteCommission::Cpe,
            None
        )
        .await
    ));

    // Sans parent, la commission est incomplète : pas de séance.
    let plan = |h: i64| {
        (
            Utc::now() + Duration::days(3) + Duration::hours(h),
            "Salle de réunion",
        )
    };
    let (debut, lieu) = plan(0);
    assert!(refuse(
        ent.discipline_planifier_commission_for_actor(etab, dir.0, dir.1, debut, lieu, dir.0)
            .await
    ));
    ent.discipline_ajouter_membre_commission_for_actor(
        etab,
        dir.0,
        dir.1,
        cast.parent_tom.user_id,
        QualiteCommission::Parent,
        None,
    )
    .await
    .unwrap();
    assert!(
        refuse(
            ent.discipline_planifier_commission_for_actor(etab, dir.0, dir.1, debut, lieu, cpe.0)
                .await
        ),
        "le président de séance est un président"
    );
    assert!(interdit(
        ent.discipline_planifier_commission_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            debut,
            lieu,
            dir.0
        )
        .await
    ));
    let seance = ent
        .discipline_planifier_commission_for_actor(etab, dir.0, dir.1, debut, lieu, dir.0)
        .await
        .expect("séance");
    assert!(seance.numero.starts_with("CE-"));

    // Cas : proposé par la CPE, saisi par la direction (la CPE ne saisit pas) ; un second cas en cours refusé.
    let c1 = ent
        .discipline_proposer_cas_commission_for_actor(
            etab,
            cpe.0,
            cpe.1,
            lea,
            MotifCommission::Comportement,
            "Comportement répété en classe malgré les punitions.",
        )
        .await
        .expect("proposé");
    assert!(refuse(
        ent.discipline_proposer_cas_commission_for_actor(
            etab,
            cpe.0,
            cpe.1,
            lea,
            MotifCommission::Autre,
            "x"
        )
        .await
    ));
    assert!(interdit(
        ent.discipline_saisir_commission_for_actor(etab, cpe.0, cpe.1, c1.id, true, None)
            .await
    ));
    assert!(
        refuse(
            ent.discipline_inscrire_cas_commission_for_actor(
                etab, dir.0, dir.1, seance.id, c1.id, debut
            )
            .await
        ),
        "pas encore saisi"
    );
    let c1 = ent
        .discipline_saisir_commission_for_actor(etab, dir.0, dir.1, c1.id, true, None)
        .await
        .expect("saisi");
    assert_eq!(c1.etat, "saisi");
    let c2 = ent
        .discipline_proposer_cas_commission_for_actor(
            etab,
            cpe.0,
            cpe.1,
            tom,
            MotifCommission::Absenteisme,
            "Absences répétées le lundi matin.",
        )
        .await
        .unwrap();
    assert!(
        refuse(
            ent.discipline_saisir_commission_for_actor(etab, dir.0, dir.1, c2.id, false, None)
                .await
        ),
        "refus motivé"
    );
    ent.discipline_saisir_commission_for_actor(etab, dir.0, dir.1, c2.id, true, None)
        .await
        .unwrap();

    // Horaires : dans la demi-journée, quinze minutes entre deux familles ; l'invitation dit « aucune sanction ».
    assert!(refuse(
        ent.discipline_inscrire_cas_commission_for_actor(
            etab,
            dir.0,
            dir.1,
            seance.id,
            c1.id,
            debut - Duration::minutes(30)
        )
        .await
    ));
    let i1 = ent
        .discipline_inscrire_cas_commission_for_actor(etab, dir.0, dir.1, seance.id, c1.id, debut)
        .await
        .expect("inscrit");
    assert!(
        i1.invitation.contains("ne prononce aucune sanction"),
        "{}",
        i1.invitation
    );
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.commission_invitation'
                                AND payload->>'famille' = 'true'", c1.id).await, 1);
    assert!(
        refuse(
            ent.discipline_inscrire_cas_commission_for_actor(
                etab,
                dir.0,
                dir.1,
                seance.id,
                c2.id,
                debut + Duration::minutes(10)
            )
            .await
        ),
        "familles qui se croisent"
    );
    ent.discipline_inscrire_cas_commission_for_actor(
        etab,
        dir.0,
        dir.1,
        seance.id,
        c2.id,
        debut + Duration::minutes(30),
    )
    .await
    .expect("second horaire");

    // Examen : pas avant la séance ; puis séance ramenée à maintenant.
    let examen = |mesures| ExaminerCas {
        presents: Some("L'élève, sa mère, la CPE, le professeur principal.".into()),
        propositions: Some("Tutorat et point mensuel.".into()),
        compte_rendu:
            "La famille adhère aux propositions ; l'élève s'engage à un tutorat hebdomadaire."
                .into(),
        mesures,
    };
    assert!(refuse(
        ent.discipline_examiner_cas_commission_for_actor(etab, dir.0, dir.1, c1.id, examen(vec![]))
            .await
    ));
    {
        let mut tx = ent.pool_verif().begin().await.unwrap();
        sqlx::query("SET LOCAL session_replication_role = replica")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE ent_dis_commission_seance SET debut = now() - interval '1 hour' WHERE id = $1",
        )
        .bind(seance.id)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }
    let ex = ent
        .discipline_examiner_cas_commission_for_actor(
            etab,
            dir.0,
            dir.1,
            c1.id,
            examen(vec![MesureProposee {
                type_id: tutorat.id,
                responsable_user_id: cast.prof.user_id,
                debut: jour,
                echeance_bilan: jour + Duration::days(5),
                precision: None,
            }]),
        )
        .await
        .expect("examiné");
    assert_eq!(ex.cas.etat, "examine");
    assert_eq!(ex.mesures.len(), 1);
    assert_eq!(ex.mesures[0].origine_type, "commission");
    // La commission ne sanctionne pas : aucune sanction n'existe pour l'élève.
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_sanction WHERE eleve_id = $1",
            lea
        )
        .await,
        0
    );
    let ech = ent
        .discipline_echeances_educatives_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert!(
        ech.bilans_mesures.iter().any(|x| x.id == ex.mesures[0].id),
        "bilan dû sous sept jours"
    );
    assert!(
        refuse(
            ent.discipline_examiner_cas_commission_for_actor(
                etab,
                dir.0,
                dir.1,
                c1.id,
                examen(vec![])
            )
            .await
        ),
        "déjà examiné"
    );

    // Clôture refusée tant qu'un cas attend ; le cas de Tom se désinscrit, puis la séance se clôt.
    assert!(refuse(
        ent.discipline_clore_commission_for_actor(etab, dir.0, dir.1, seance.id)
            .await
    ));
    let c2 = ent
        .discipline_desinscrire_cas_commission_for_actor(etab, dir.0, dir.1, c2.id)
        .await
        .expect("désinscrit");
    assert_eq!(c2.etat, "saisi");
    assert!(c2.horaire.is_none());
    let t = ent
        .discipline_clore_commission_for_actor(etab, dir.0, dir.1, seance.id)
        .await
        .expect("tenue");
    assert_eq!(t.seance.etat, "tenue");
    assert!(refuse(
        ent.discipline_annuler_commission_for_actor(etab, dir.0, dir.1, seance.id, "x")
            .await
    ));

    // Annulation d'une autre séance : le cas revient « saisi » ; retrait motivé.
    let (d2, l2) = plan(24);
    let s2 = ent
        .discipline_planifier_commission_for_actor(etab, dir.0, dir.1, d2, l2, dir.0)
        .await
        .unwrap();
    ent.discipline_inscrire_cas_commission_for_actor(etab, dir.0, dir.1, s2.id, c2.id, d2)
        .await
        .unwrap();
    ent.discipline_annuler_commission_for_actor(
        etab,
        dir.0,
        dir.1,
        s2.id,
        "Président indisponible.",
    )
    .await
    .expect("annulée");
    assert_eq!(
        ent.discipline_cas_commission_eleve_for_actor(etab, dir.0, dir.1, tom)
            .await
            .unwrap()[0]
            .etat,
        "saisi"
    );
    ent.discipline_retirer_cas_commission_for_actor(
        etab,
        dir.0,
        dir.1,
        c2.id,
        "La famille a déménagé.",
    )
    .await
    .expect("retiré");
}
