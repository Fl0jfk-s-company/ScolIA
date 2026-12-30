//! Socle 10 (emploi du temps), lot T13 : demandes des professeurs.
//! Base locale de test (feature `labo`). Chaque test crée son propre établissement.

use super::*;
use crate::edt_demandes::{CmdDecision, CmdDemande};
use crate::tests_edt_t1_t2::{acteur, adm, dir, h, labo};
use crate::tests_edt_t3::{cadre, creneau_autre, salle_cap, seance_du, Cadre};
use chrono::{Duration, NaiveDate};
use ent_auth::Role;
use uuid::Uuid;

fn prof_a(cast: &LaboCast) -> Acteur<'static> {
    acteur(cast, cast.prof.user_id, Role::Prof)
}

fn collegue(cast: &LaboCast) -> (Uuid, Acteur<'static>) {
    let p = cast
        .profs
        .iter()
        .find(|p| p.user_id != cast.prof.user_id)
        .unwrap();
    (p.user_id, acteur(cast, p.user_id, Role::Prof))
}

fn est_forbidden<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}
fn est_404<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}
fn est_409<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::Conflit))
    )
}

async fn compte(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(ent.pool())
        .await
        .unwrap()
}

fn deplacement(seance: Uuid, c: &Cadre) -> CmdDemande {
    CmdDemande {
        nature: "deplacement".into(),
        seance_id: seance,
        nouveau_jour: Some(c.lundi + Duration::days(1)),
        heure_debut: Some(h(14, 0)),
        heure_fin: Some(h(15, 0)),
        raison: Some("Sortie de la 4B le lundi".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn t13_deplacement_demande_puis_acceptation_applique_avec_origine_demande() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let e = cast.etablissement_id;
    let c = cadre(&ent, &cast).await;
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let p = prof_a(&cast);
    let r = ent
        .edt_demande_deposer(&p, &deplacement(s, &c))
        .await
        .unwrap();
    assert_eq!(r.demande.etat, "en_attente_adjoint");
    assert!(!r.appliquee);
    // Rien n'a changé dans le réel tant que l'adjoint n'a pas décidé.
    assert_eq!(
        compte(
            &ent,
            "SELECT count(*) FROM ent_edt_modification WHERE seance_id = $1",
            s
        )
        .await,
        0
    );
    // Deux clics = une demande.
    assert!(est_409(
        ent.edt_demande_deposer(&p, &deplacement(s, &c)).await
    ));
    // Le professeur ne traite pas, ne règle pas ; un collègue ne peut pas viser SA séance (404).
    assert!(est_forbidden(
        ent.edt_demande_traiter(
            &p,
            r.demande.id,
            &CmdDecision {
                accepte: true,
                motif: None
            }
        )
        .await
    ));
    assert!(est_forbidden(
        ent.edt_demande_reglage_ecrire(&adm(&cast), false).await
    ));
    let (_, autre) = collegue(&cast);
    assert!(est_404(
        ent.edt_demande_deposer(&autre, &deplacement(s, &c)).await
    ));
    assert!(ent.edt_demandes_mes(&autre).await.unwrap().is_empty());
    // La file de l'adjoint ; un refus exige un motif.
    let file = ent.edt_demandes_lister(&adm(&cast), None).await.unwrap();
    assert_eq!(file.len(), 1);
    // L'adjoint sait qui demande et pour quelle séance avant de décider.
    let dit = &file[0].precisions;
    assert!(
        dit.len() >= 2 && dit[0].starts_with("Demandé par ") && dit[1].starts_with("Séance : "),
        "{dit:?}"
    );
    assert!(ent
        .edt_demande_traiter(
            &adm(&cast),
            r.demande.id,
            &CmdDecision {
                accepte: false,
                motif: None
            }
        )
        .await
        .is_err());
    // Acceptation : la modification est appliquée, journalisée avec l'origine « demande ».
    let t = ent
        .edt_demande_traiter(
            &adm(&cast),
            r.demande.id,
            &CmdDecision {
                accepte: true,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert!(t.appliquee, "{t:?}");
    assert_eq!(t.demande.etat, "acceptee");
    assert!(!t.demande.auto);
    let (origine, origine_ref): (String, Option<Uuid>) =
        sqlx::query_as("SELECT origine, origine_ref FROM ent_edt_modification WHERE id = $1")
            .bind(t.demande.modification_id.unwrap())
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert_eq!(
        (origine.as_str(), origine_ref),
        ("demande", Some(r.demande.id))
    );
    // Une demande décidée ne se décide plus ni ne s'annule.
    assert!(est_409(
        ent.edt_demande_traiter(
            &adm(&cast),
            r.demande.id,
            &CmdDecision {
                accepte: false,
                motif: Some("x".into())
            }
        )
        .await
    ));
    assert!(est_409(ent.edt_demande_annuler(&p, r.demande.id).await));
    // Le journal des transitions est en ajout seul.
    assert_eq!(
        compte(
            &ent,
            "SELECT count(*) FROM ent_edt_demande_journal WHERE demande_id = $1",
            r.demande.id
        )
        .await,
        2
    );
    assert!(
        sqlx::query("DELETE FROM ent_edt_demande_journal WHERE demande_id = $1")
            .bind(r.demande.id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    assert!(
        nb(&ent, e, "edt.demande_deposee").await >= 1
            && nb(&ent, e, "edt.demande_decidee").await >= 1
    );
}

async fn nb(ent: &PgEnt, etab: Uuid, t: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = $2",
    )
    .bind(etab)
    .bind(t)
    .fetch_one(ent.pool())
    .await
    .unwrap()
}

#[tokio::test]
async fn t13_refus_et_annulation_ne_changent_rien() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let c = cadre(&ent, &cast).await;
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let p = prof_a(&cast);
    let r = ent
        .edt_demande_deposer(&p, &deplacement(s, &c))
        .await
        .unwrap();
    let t = ent
        .edt_demande_traiter(
            &dir(&cast),
            r.demande.id,
            &CmdDecision {
                accepte: false,
                motif: Some("Salle indisponible ce jour-là".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!((t.demande.etat.as_str(), t.appliquee), ("refusee", false));
    assert_eq!(
        t.demande.decision_motif.as_deref(),
        Some("Salle indisponible ce jour-là")
    );
    assert_eq!(
        compte(
            &ent,
            "SELECT count(*) FROM ent_edt_modification WHERE seance_id = $1",
            s
        )
        .await,
        0
    );
    // Une nouvelle demande est de nouveau possible, puis retirée par son auteur.
    let r2 = ent
        .edt_demande_deposer(&p, &deplacement(s, &c))
        .await
        .unwrap();
    let (_, autre) = collegue(&cast);
    assert!(est_404(
        ent.edt_demande_annuler(&autre, r2.demande.id).await
    ));
    let a = ent.edt_demande_annuler(&p, r2.demande.id).await.unwrap();
    assert_eq!(a.etat, "annulee");
    let mes = ent.edt_demandes_mes(&p).await.unwrap();
    assert_eq!(mes.len(), 2);
    assert_eq!(
        compte(
            &ent,
            "SELECT count(*) FROM ent_edt_modification WHERE seance_id = $1",
            s
        )
        .await,
        0
    );
}

#[tokio::test]
async fn t13_echange_accepte_par_les_deux_puis_par_ladjoint_refus_du_collegue_sans_effet() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let e = cast.etablissement_id;
    let c = cadre(&ent, &cast).await;
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let (col_id, col) = collegue(&cast);
    creneau_autre(&ent, &cast, "5A", col_id, 1, h(10, 0), h(11, 0), None).await;
    ent.ref_generer_seances(
        &adm(&cast),
        c.d.annee_id,
        Some(c.lundi),
        Some(c.lundi + Duration::days(7)),
    )
    .await
    .unwrap();
    let s_col: Uuid = sqlx::query_scalar("SELECT id FROM ent_edt_seance WHERE etablissement_id = $1 AND prof_user_id = $2 AND jour = $3")
        .bind(e)
        .bind(col_id)
        .bind(c.lundi)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    let p = prof_a(&cast);
    let cmd = CmdDemande {
        nature: "echange".into(),
        seance_id: s,
        collegue_seance_id: Some(s_col),
        ..Default::default()
    };
    // On ne s'échange pas avec soi-même.
    assert!(ent
        .edt_demande_deposer(
            &p,
            &CmdDemande {
                collegue_seance_id: Some(s),
                ..Default::default()
            }
        )
        .await
        .is_err());
    let r = ent.edt_demande_deposer(&p, &cmd).await.unwrap();
    assert_eq!(r.demande.etat, "en_attente_collegue");
    assert_eq!(r.demande.collegue_user_id, Some(col_id));
    // L'adjoint ne peut pas court-circuiter le collègue ; le demandeur ne répond pas à sa place.
    assert!(est_409(
        ent.edt_demande_traiter(
            &adm(&cast),
            r.demande.id,
            &CmdDecision {
                accepte: true,
                motif: None
            }
        )
        .await
    ));
    assert!(est_404(
        ent.edt_demande_repondre_echange(&p, r.demande.id, true)
            .await
    ));
    // Le collègue voit la proposition dans ses demandes.
    let recues = ent.edt_demandes_mes(&col).await.unwrap();
    assert_eq!(recues.len(), 1);
    assert_eq!(
        recues[0].precisions.len(),
        3,
        "qui, sa séance, la mienne : {:?}",
        recues[0].precisions
    );
    let d = ent
        .edt_demande_repondre_echange(&col, r.demande.id, true)
        .await
        .unwrap();
    assert_eq!(
        (d.etat.as_str(), d.collegue_accepte),
        ("en_attente_adjoint", Some(true))
    );
    let t = ent
        .edt_demande_traiter(
            &adm(&cast),
            r.demande.id,
            &CmdDecision {
                accepte: true,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(t.demande.etat, "acceptee");
    // Les deux mouvements sont appliqués ensemble : chaque séance prend le créneau de l'autre.
    assert!(t.appliquee, "{t:?}");
    assert_eq!(nb(&ent, e, "edt.echange_accepte").await, 1);
    for seance in [s, s_col] {
        assert_eq!(compte(&ent, "SELECT count(*) FROM ent_edt_modification WHERE seance_id = $1 AND origine = 'demande'", seance).await, 1);
    }
    let debut = |id: Uuid| {
        let pool = ent.pool().clone();
        async move {
            sqlx::query_scalar::<_, chrono::NaiveTime>(
                "SELECT heure_debut FROM ent_edt_seance WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(debut(s_col).await, h(8, 0));
    assert_eq!(debut(s).await, h(10, 0));

    // CL-59 : le collègue refuse, rien ne change et la demande est close.
    let c2 = Cadre {
        d: c.d,
        cr: c.cr,
        lundi: c.lundi + Duration::days(7),
    };
    let s2 = seance_du(&ent, c2.cr, c2.lundi).await;
    let s2_col: Uuid = sqlx::query_scalar("SELECT id FROM ent_edt_seance WHERE etablissement_id = $1 AND prof_user_id = $2 AND jour = $3 LIMIT 1")
        .bind(e)
        .bind(col_id)
        .bind(c2.lundi)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    let r2 = ent
        .edt_demande_deposer(
            &p,
            &CmdDemande {
                nature: "echange".into(),
                seance_id: s2,
                collegue_seance_id: Some(s2_col),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let d2 = ent
        .edt_demande_repondre_echange(&col, r2.demande.id, false)
        .await
        .unwrap();
    assert_eq!(
        (d2.etat.as_str(), d2.collegue_accepte),
        ("refusee", Some(false))
    );
    assert!(est_409(
        ent.edt_demande_repondre_echange(&col, r2.demande.id, true)
            .await
    ));
    assert_eq!(
        compte(
            &ent,
            "SELECT count(*) FROM ent_edt_modification WHERE seance_id = $1",
            s2
        )
        .await,
        0
    );
    assert!(ent
        .edt_demandes_lister(&adm(&cast), None)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn t13_salle_sans_conflit_acceptee_seule_reglable_conflit_laisse_a_ladjoint() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let c = cadre(&ent, &cast).await;
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let s_suiv = seance_du(&ent, c.cr, c.lundi + Duration::days(7)).await;
    let s_apres = seance_du(&ent, c.cr, c.lundi + Duration::days(14)).await;
    let libre = salle_cap(&ent, &cast, "B20", Some(40)).await;
    let p = prof_a(&cast);
    let salle = |seance: Uuid, lieu: Uuid| CmdDemande {
        nature: "salle".into(),
        seance_id: seance,
        lieu_id: Some(lieu),
        ..Default::default()
    };
    // Par défaut (Q-EDT13) : salle libre → acceptée et appliquée seule.
    assert!(ent.edt_demande_reglage_lire(&dir(&cast)).await.unwrap());
    let r = ent.edt_demande_deposer(&p, &salle(s, libre)).await.unwrap();
    assert!(
        r.appliquee && r.demande.auto && r.demande.etat == "acceptee",
        "{r:?}"
    );
    assert_eq!(
        compte(&ent, "SELECT count(*) FROM ent_edt_modification WHERE seance_id = $1 AND origine = 'demande'", s).await,
        1
    );
    // Salle occupée par un autre professeur au même moment : aucune auto-acceptation, les conflits sont rendus.
    let occupee = salle_cap(&ent, &cast, "B21", Some(40)).await;
    let (col_id, _) = collegue(&cast);
    creneau_autre(&ent, &cast, "5A", col_id, 1, h(8, 0), h(9, 0), Some("B21")).await;
    ent.ref_generer_seances(
        &adm(&cast),
        c.d.annee_id,
        Some(c.lundi),
        Some(c.lundi + Duration::days(14)),
    )
    .await
    .unwrap();
    let r2 = ent
        .edt_demande_deposer(&p, &salle(s_suiv, occupee))
        .await
        .unwrap();
    assert!(!r2.appliquee && !r2.conflits.is_empty(), "{r2:?}");
    assert_eq!(r2.demande.etat, "en_attente_adjoint");
    // L'adjoint la reçoit ; son acceptation bute sur le conflit dur et la demande reste en attente.
    let t = ent
        .edt_demande_traiter(
            &adm(&cast),
            r2.demande.id,
            &CmdDecision {
                accepte: true,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert!(!t.appliquee && !t.conflits.is_empty(), "{t:?}");
    assert_eq!(t.demande.etat, "en_attente_adjoint");
    // L'interrupteur coupé : même une salle libre attend l'adjoint ; la direction seule le règle.
    assert!(est_forbidden(
        ent.edt_demande_reglage_ecrire(&adm(&cast), false).await
    ));
    assert!(!ent
        .edt_demande_reglage_ecrire(&dir(&cast), false)
        .await
        .unwrap());
    assert!(!ent.edt_demande_reglage_lire(&adm(&cast)).await.unwrap());
    let r3 = ent
        .edt_demande_deposer(&p, &salle(s_apres, libre))
        .await
        .unwrap();
    assert!(!r3.appliquee && r3.demande.etat == "en_attente_adjoint" && !r3.demande.auto);
    let t3 = ent
        .edt_demande_traiter(
            &adm(&cast),
            r3.demande.id,
            &CmdDecision {
                accepte: true,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert!(t3.appliquee && t3.demande.etat == "acceptee" && !t3.demande.auto);
}

#[tokio::test]
async fn t13_rattrapage_accepte_ajoute_une_seance_et_formes_invalides_refusees() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let c = cadre(&ent, &cast).await;
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let p = prof_a(&cast);
    let avant = compte(
        &ent,
        "SELECT count(*) FROM ent_edt_seance WHERE cours_id = $1",
        c.d.cours,
    )
    .await;
    let r = ent
        .edt_demande_deposer(
            &p,
            &CmdDemande {
                nature: "rattrapage".into(),
                seance_id: s,
                nouveau_jour: Some(c.lundi + Duration::days(2)),
                heure_debut: Some(h(16, 0)),
                heure_fin: Some(h(17, 0)),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(r.demande.etat, "en_attente_adjoint");
    let t = ent
        .edt_demande_traiter(
            &adm(&cast),
            r.demande.id,
            &CmdDecision {
                accepte: true,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert!(t.appliquee, "{t:?}");
    assert_eq!(
        compte(
            &ent,
            "SELECT count(*) FROM ent_edt_seance WHERE cours_id = $1",
            c.d.cours
        )
        .await,
        avant + 1
    );
    // Formes invalides : nature inconnue, heures inversées, salle sans lieu, jour passé.
    let mut mauvais = deplacement(s, &c);
    mauvais.nature = "inconnue".into();
    assert!(ent.edt_demande_deposer(&p, &mauvais).await.is_err());
    let mut mauvais = deplacement(s, &c);
    mauvais.heure_fin = Some(h(13, 0));
    assert!(ent.edt_demande_deposer(&p, &mauvais).await.is_err());
    assert!(ent
        .edt_demande_deposer(
            &p,
            &CmdDemande {
                nature: "salle".into(),
                seance_id: s,
                ..Default::default()
            }
        )
        .await
        .is_err());
    let mut passe = deplacement(s, &c);
    passe.nouveau_jour = Some(NaiveDate::from_ymd_opt(2020, 1, 6).unwrap());
    assert!(ent.edt_demande_deposer(&p, &passe).await.is_err());
    // Ni la vie scolaire ni la comptabilité ne déposent ou ne traitent.
    assert!(est_forbidden(
        ent.edt_demande_deposer(&dir(&cast), &deplacement(s, &c))
            .await
    ));
    assert!(est_forbidden(ent.edt_demandes_lister(&p, None).await));
}

/// Pendant que l'adjoint accepte, la demande reste verrouillée : une annulation simultanée attend et trouve la demande
/// décidée (jamais un emploi du temps modifié avec une demande annulée).
#[tokio::test]
async fn t13_annulation_pendant_l_acceptation_attend_la_decision() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let c = cadre(&ent, &cast).await;
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let p = prof_a(&cast);
    let id = ent
        .edt_demande_deposer(&p, &deplacement(s, &c))
        .await
        .unwrap()
        .demande
        .id;
    // La séance est tenue par une autre transaction : l'acceptation s'arrête au milieu de la modification.
    let mut tiers = ent.pool().begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *tiers)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM ent_edt_seance WHERE id = $1 FOR UPDATE")
        .bind(s)
        .execute(&mut *tiers)
        .await
        .unwrap();
    let a = adm(&cast);
    let decision = CmdDecision {
        accepte: true,
        motif: None,
    };
    let (t, ()) = tokio::join!(ent.edt_demande_traiter(&a, id, &decision), async {
        let mut arretee = false;
        for _ in 0..200 {
            arretee = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE $1 = ANY (pg_blocking_pids(pid)))")
                .bind(pid)
                .fetch_one(ent.pool())
                .await
                .unwrap();
            if arretee {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(arretee, "témoin : l'acceptation attend la séance");
        // Ce que ferait l'annulation : prendre la demande. Elle est tenue par l'acceptation.
        let prise = sqlx::query("SELECT id FROM ent_edt_demande WHERE id = $1 FOR UPDATE NOWAIT")
            .bind(id)
            .execute(ent.pool())
            .await;
        let code = prise.err().and_then(|e| {
            e.as_database_error()
                .and_then(|d| d.code().map(|c| c.into_owned()))
        });
        assert_eq!(
            code.as_deref(),
            Some("55P03"),
            "la demande est verrouillée pendant la modification"
        );
        tiers.rollback().await.unwrap();
    });
    let t = t.unwrap();
    assert!(t.appliquee && t.demande.etat == "acceptee", "{t:?}");
    assert!(est_409(ent.edt_demande_annuler(&p, id).await));
    assert_eq!(
        compte(
            &ent,
            "SELECT count(*) FROM ent_edt_modification WHERE seance_id = $1",
            s
        )
        .await,
        1
    );
}

/// Échange entre deux jours : appliqué en entier, ou pas du tout quand l'un des deux mouvements est bloqué.
#[tokio::test]
async fn t13_echange_entre_deux_jours_tout_ou_rien() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let e = cast.etablissement_id;
    let c = cadre(&ent, &cast).await;
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let (col_id, col) = collegue(&cast);
    let mardi = c.lundi + Duration::days(1);
    creneau_autre(&ent, &cast, "5A", col_id, 2, h(10, 0), h(11, 0), None).await;
    ent.ref_generer_seances(
        &adm(&cast),
        c.d.annee_id,
        Some(c.lundi),
        Some(c.lundi + Duration::days(8)),
    )
    .await
    .unwrap();
    let seance_de = |jour: NaiveDate| {
        let pool = ent.pool().clone();
        async move {
            sqlx::query_scalar::<_, Uuid>("SELECT id FROM ent_edt_seance WHERE etablissement_id = $1 AND prof_user_id = $2 AND jour = $3")
                .bind(e)
                .bind(col_id)
                .bind(jour)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let p = prof_a(&cast);
    let echanger = |mienne: Uuid, sienne: Uuid| CmdDemande {
        nature: "echange".into(),
        seance_id: mienne,
        collegue_seance_id: Some(sienne),
        ..Default::default()
    };

    let s_col = seance_de(mardi).await;
    let r = ent
        .edt_demande_deposer(&p, &echanger(s, s_col))
        .await
        .unwrap();
    ent.edt_demande_repondre_echange(&col, r.demande.id, true)
        .await
        .unwrap();
    let t = ent
        .edt_demande_traiter(
            &adm(&cast),
            r.demande.id,
            &CmdDecision {
                accepte: true,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert!(t.appliquee, "{t:?}");
    let arrivees: Vec<(Uuid, NaiveDate, chrono::NaiveTime)> = sqlx::query_as(
        "SELECT prof_user_id, jour, heure_debut FROM ent_edt_seance
          WHERE etablissement_id = $1 AND source = 'deplacement' ORDER BY jour",
    )
    .bind(e)
    .fetch_all(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        arrivees,
        vec![
            (col_id, c.lundi, h(8, 0)),
            (cast.prof.user_id, mardi, h(10, 0))
        ]
    );

    // La semaine suivante : le collègue n'est pas libre à l'heure visée, rien ne bouge pour aucun des deux.
    let lundi2 = c.lundi + Duration::days(7);
    let s2 = seance_du(&ent, c.cr, lundi2).await;
    let s2_col = seance_de(mardi + Duration::days(7)).await;
    let r2 = ent
        .edt_demande_deposer(&p, &echanger(s2, s2_col))
        .await
        .unwrap();
    ent.edt_demande_repondre_echange(&col, r2.demande.id, true)
        .await
        .unwrap();
    // Un autre cours du collègue, posé à la main ce lundi-là à 8 h 30, l'empêche de prendre la place du demandeur.
    let autre = creneau_autre(&ent, &cast, "3B", col_id, 4, h(15, 0), h(16, 0), None).await;
    sqlx::query(
        "INSERT INTO ent_edt_seance (id, etablissement_id, annee_id, creneau_id, jour, classe, prof_user_id, matiere_libelle,
                heure_debut, heure_fin, demi_journee, statut, source)
         SELECT gen_random_uuid(), etablissement_id, annee_id, $5, $2, '3B', prof_user_id, matiere_libelle,
                $3, $4, 'matin', 'prevue', 'edt' FROM ent_edt_seance WHERE id = $1",
    )
    .bind(s2_col)
    .bind(lundi2)
    .bind(h(8, 30))
    .bind(h(9, 30))
    .bind(autre)
    .execute(ent.pool())
    .await
    .unwrap();
    let t2 = ent
        .edt_demande_traiter(
            &adm(&cast),
            r2.demande.id,
            &CmdDecision {
                accepte: true,
                motif: None,
            },
        )
        .await
        .unwrap();
    assert!(!t2.appliquee && !t2.conflits.is_empty(), "{t2:?}");
    assert_eq!(t2.demande.etat, "en_attente_adjoint");
    for seance in [s2, s2_col] {
        assert_eq!(
            compte(
                &ent,
                "SELECT count(*) FROM ent_edt_modification WHERE seance_id = $1",
                seance
            )
            .await,
            0
        );
    }
}

/// 10/T12 et T3 : les séances du jour pour choisir un cours (droits), et les avis d'une demande.
#[tokio::test]
async fn t13_seances_du_jour_et_avis_d_une_demande() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let c = cadre(&ent, &cast).await;
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let p = prof_a(&cast);
    let (autre_id, autre) = collegue(&cast);
    let mes = ent
        .edt_seances_du_jour(&p, c.lundi, None, Some(cast.prof.user_id))
        .await
        .unwrap();
    assert!(
        mes.iter()
            .any(|x| x.id == s && !x.passee && x.modifications.is_empty()),
        "{mes:?}"
    );
    // Un professeur ne lit pas la journée d'un collègue, ni une classe qu'il n'a pas, ni tout l'établissement.
    assert!(est_forbidden(
        ent.edt_seances_du_jour(&autre, c.lundi, None, Some(cast.prof.user_id))
            .await
    ));
    let classe = mes
        .iter()
        .find(|x| x.id == s)
        .unwrap()
        .classe_id
        .expect("classe");
    assert!(est_forbidden(
        ent.edt_seances_du_jour(&autre, c.lundi, Some(classe), None)
            .await
    ));
    assert!(ent
        .edt_seances_du_jour(&p, c.lundi, None, None)
        .await
        .is_err());
    assert!(!ent
        .edt_seances_du_jour(&adm(&cast), c.lundi, Some(classe), None)
        .await
        .unwrap()
        .is_empty());

    let avis = "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'edt.demande'";
    let r = ent
        .edt_demande_deposer(&p, &deplacement(s, &c))
        .await
        .unwrap();
    assert!(
        compte(&ent, avis, cast.administratif.user_id).await >= 1,
        "l'adjoint est averti du dépôt"
    );
    assert_eq!(compte(&ent, avis, autre_id).await, 0);
    ent.edt_demande_traiter(
        &adm(&cast),
        r.demande.id,
        &CmdDecision {
            accepte: true,
            motif: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        compte(&ent, avis, cast.prof.user_id).await,
        1,
        "le demandeur reçoit la décision"
    );
}

/// La vue de la semaine montre l'heure changée d'une séance modifiée.
#[tokio::test]
async fn t3_la_semaine_montre_la_seance_deplacee() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let c = cadre(&ent, &cast).await;
    let s = seance_du(&ent, c.cr, c.lundi).await;
    let r = ent
        .edt_demande_deposer(&prof_a(&cast), &deplacement(s, &c))
        .await
        .unwrap();
    ent.edt_demande_traiter(
        &adm(&cast),
        r.demande.id,
        &CmdDecision {
            accepte: true,
            motif: None,
        },
    )
    .await
    .unwrap();
    let mardi = ent
        .edt_seances_du_jour(
            &adm(&cast),
            c.lundi + Duration::days(1),
            None,
            Some(cast.prof.user_id),
        )
        .await
        .unwrap();
    assert!(mardi.iter().any(|x| x.heure_debut == h(14, 0)), "{mardi:?}");
}
