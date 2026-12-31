//! Socle 21, lot V4b « séances de rattrapage, sujets adaptés, partage avec l'AESH, conflits d'accompagnement » : tests
//! sur base (feature `labo`), EVA-259 à 261, EVA-266 à 268, CE-81, CE-84, CE-85.
//! Aucune horloge réelle : jour fixe 2031-10-20 (monde V1 : année 2031-2032), dates fixes.

use super::*;
use crate::cahier::FichierDepot;
use crate::evaluations_v4b::types_v4b;
use crate::tests_evaluations::labo;
use crate::tests_evaluations_v1::{d, monde_v1, DIR, PROF, W};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::DomainError;
use ent_object::presign::Presigner;
use ent_types::evaluations_v3::*;
use ent_types::evaluations_v4::*;
use ent_types::evaluations_v4b::*;
use uuid::Uuid;

const CPE: &str = "cpe";
const COMPTA: &str = "compta";

fn jour() -> NaiveDate {
    d(2031, 10, 20)
}

fn maintenant() -> DateTime<Utc> {
    jour().and_hms_opt(12, 0, 0).unwrap().and_utc()
}

fn h(hh: u32, mm: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hh, mm, 0).unwrap()
}

async fn creer_par(
    ent: &PgEnt,
    w: &W,
    prof: Uuid,
    cours: Uuid,
    titre: &str,
    date: NaiveDate,
    annoncee: bool,
) -> Uuid {
    ent.eva_v3_creer_evaluation_for_actor(
        w.etab,
        prof,
        PROF,
        jour(),
        maintenant(),
        &CreerEvaluationV3Body {
            cours_id: cours,
            titre: titre.into(),
            date_eval: date,
            bareme_m: 20_000,
            coef_m: 1_000,
            comptage: None,
            hors_bareme_autorise: false,
            sous_matiere_id: None,
            restreinte_a: vec![],
            publication: None,
            publication_prevue_le: None,
            annoncee,
        },
    )
    .await
    .unwrap()
    .id
}

async fn creer(ent: &PgEnt, w: &W, titre: &str, date: NaiveDate, annoncee: bool) -> Uuid {
    creer_par(ent, w, w.prof, w.cours_maths, titre, date, annoncee).await
}

async fn prof_du_cours(ent: &PgEnt, w: &W, cours: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT prof_user_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND cours_id = $2 LIMIT 1",
    )
    .bind(w.etab)
    .bind(cours)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// Une séance de l'EDT du cours ce jour-là, aux horaires donnés.
async fn seance_edt(
    ent: &PgEnt,
    w: &W,
    cours: Uuid,
    prof: Uuid,
    matiere: Uuid,
    jour_s: NaiveDate,
    debut: &str,
    fin: &str,
) {
    let creneau = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_edt_creneau (id, etablissement_id, classe, matiere_id, matiere_libelle, prof_user_id, jour_semaine,
                                      heure_debut, heure_fin, classe_id, cours_id)
         VALUES ($1, $2, 'A', $3, 'Matière', $4, 4, $5::time, $6::time, $7, $8)",
    )
    .bind(creneau)
    .bind(w.etab)
    .bind(matiere)
    .bind(prof)
    .bind(debut)
    .bind(fin)
    .bind(w.classe_a)
    .bind(cours)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_edt_seance (id, etablissement_id, annee_id, creneau_id, jour, classe_id, classe, prof_user_id,
                                     matiere_id, matiere_libelle, heure_debut, heure_fin, cours_id)
         VALUES ($1, $2, $3, $4, $5, $6, 'A', $7, $8, 'Matière', $9::time, $10::time, $11)",
    )
    .bind(Uuid::new_v4())
    .bind(w.etab)
    .bind(w.annee)
    .bind(creneau)
    .bind(jour_s)
    .bind(w.classe_a)
    .bind(prof)
    .bind(matiere)
    .bind(debut)
    .bind(fin)
    .bind(cours)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

async fn amenagement(ent: &PgEnt, w: &W, eleve: Uuid, code: &str) {
    sqlx::query(
        "INSERT INTO ent_amenagement (id, etablissement_id, eleve_id, code, portee, date_debut, defini_par_user_id)
         VALUES ($1, $2, $3, $4, 'examen', '2031-09-01', $5)",
    )
    .bind(Uuid::new_v4())
    .bind(w.etab)
    .bind(eleve)
    .bind(code)
    .bind(w.direction)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

async fn affecter_aesh(ent: &PgEnt, w: &W, eleve: Uuid, aesh: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_aesh_affectation (id, etablissement_id, eleve_id, aesh_nom, aesh_user_id, date_debut, affecte_par_user_id)
         VALUES ($1, $2, $3, 'AESH test', $4, '2031-09-01', $5)",
    )
    .bind(id)
    .bind(w.etab)
    .bind(eleve)
    .bind(aesh)
    .bind(w.direction)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

fn fichier(texte: &str) -> FichierDepot {
    FichierDepot {
        nom: "sujet.txt".into(),
        mime_type: "text/plain".into(),
        contenu: texte.as_bytes().to_vec(),
    }
}

async fn planifier(ent: &PgEnt, w: &W, ev: Uuid, eleves: Vec<Uuid>) -> Vec<RattrapageDto> {
    ent.eva_v4_planifier_rattrapage_for_actor(
        w.etab,
        w.prof,
        PROF,
        jour(),
        &PlanifierRattrapageBody {
            evaluation_id: ev,
            eleves,
            prevu_le: d(2031, 10, 27),
            heure: Some(h(17, 0)),
            lieu: Some("Salle 12".into()),
            modalite: None,
            echeance: Some(d(2031, 10, 31)),
            motif: None,
        },
    )
    .await
    .unwrap()
}

fn seance_body(jour_s: NaiveDate, surveillant: Option<Uuid>) -> CreerSeanceRattrapageBody {
    CreerSeanceRattrapageBody {
        jour: jour_s,
        debut: h(14, 0),
        fin: h(16, 0),
        lieu: Some("Salle 5".into()),
        surveillant_user_id: surveillant,
    }
}

fn autre_prof(cast: &crate::seed::LaboCast, w: &W) -> Uuid {
    cast.profs
        .iter()
        .map(|p| p.user_id)
        .find(|x| *x != w.prof)
        .expect("un second professeur dans le labo")
}

// ───────────────────────── EVA-259 à 261, CE-81 : séance collective, constat, vue du professeur ─────────────────────────

#[tokio::test]
async fn v4b_seance_collective_inscription_constat_du_surveillant_et_vue_du_professeur() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let (a, b) = (w.eleves_a[0], w.eleves_a[1]);
    let surveillant = autre_prof(&cast, &w);
    let ev = creer(&ent, &w, "DS 1", d(2031, 10, 14), true).await;
    let convs = planifier(&ent, &w, ev, vec![a, b]).await;
    let conv = |e: Uuid| convs.iter().find(|c| c.eleve_id == e).unwrap().id;

    // Le professeur (sans `absences.justifier` ni `notes.corriger`) n'organise pas ; la famille non plus.
    for (u, r) in [
        (w.prof, PROF),
        (cast.parent_lea.user_id, "parent"),
        (cast.compta.user_id, COMPTA),
    ] {
        let x = ent
            .eva_v4b_creer_seance_for_actor(
                w.etab,
                u,
                r,
                jour(),
                &seance_body(d(2031, 10, 28), None),
            )
            .await;
        assert!(matches!(x, Err(EntDbError::Forbidden)), "{r} : {x:?}");
    }
    // Un surveillant qui n'est pas du personnel est refusé.
    let x = ent
        .eva_v4b_creer_seance_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            &seance_body(d(2031, 10, 28), Some(cast.parent_lea.user_id)),
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    // La vie scolaire organise une séance passée : refusée.
    let x = ent
        .eva_v4b_creer_seance_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            &seance_body(d(2031, 10, 19), None),
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    let s = ent
        .eva_v4b_creer_seance_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            &seance_body(d(2031, 10, 28), Some(surveillant)),
        )
        .await
        .unwrap();
    assert_eq!((s.etat.as_str(), s.version), ("prevue", 1));

    // Inscription des deux convocations (toutes matières) : la convocation prend la date, l'heure et le lieu de la séance.
    let detail = ent
        .eva_v4b_inscrire_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            s.id,
            &InscrireBody {
                rattrapages: vec![conv(a), conv(b), conv(a)],
            },
        )
        .await
        .unwrap();
    assert_eq!(detail.inscriptions.len(), 2);
    assert!(detail
        .inscriptions
        .iter()
        .all(|i| i.constat.is_none() && !i.sujet_depose));
    let (prevu, heure, lieu, version): (NaiveDate, Option<NaiveTime>, Option<String>, i32) = sqlx::query_as(
        "SELECT prevu_le, heure, lieu, version FROM eva_rattrapage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(w.etab)
    .bind(conv(a))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        (prevu, heure, lieu.as_deref(), version),
        (d(2031, 10, 28), Some(h(14, 0)), Some("Salle 5"), 2)
    );
    let histo: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM eva_rattrapage_historique WHERE etablissement_id = $1 AND rattrapage_id = $2",
    )
    .bind(w.etab)
    .bind(conv(a))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(histo, 2, "le déplacement par l'inscription est historisé");
    // Une convocation n'a qu'une inscription active.
    let x = ent
        .eva_v4b_inscrire_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            s.id,
            &InscrireBody {
                rattrapages: vec![conv(a)],
            },
        )
        .await;
    assert!(matches!(x, Err(EntDbError::ConflitDossier(_))), "{x:?}");

    // Le surveillant voit sa séance ; un autre membre du personnel non.
    let vue = ent
        .eva_v4b_seance_for_actor(w.etab, surveillant, PROF, jour(), s.id)
        .await
        .unwrap();
    assert_eq!(vue.inscriptions.len(), 2);
    assert!(
        vue.amenagements_masques,
        "module santé inactif : aucun aménagement servi"
    );
    let x = ent
        .eva_v4b_seance_for_actor(w.etab, cast.compta.user_id, COMPTA, jour(), s.id)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    let x = ent
        .eva_v4b_seance_for_actor(w.etab, cast.compta.user_id, COMPTA, jour(), Uuid::new_v4())
        .await;
    assert!(
        matches!(x, Err(EntDbError::Forbidden)),
        "inconnue = interdite pour qui n'organise pas : {x:?}"
    );
    let mes = ent
        .eva_v4b_seances_for_actor(w.etab, surveillant, PROF, d(2031, 10, 1), d(2031, 10, 31))
        .await
        .unwrap();
    assert_eq!(mes.iter().map(|x| x.id).collect::<Vec<_>>(), vec![s.id]);
    let aucune = ent
        .eva_v4b_seances_for_actor(w.etab, w.prof, PROF, d(2031, 10, 1), d(2031, 10, 31))
        .await
        .unwrap();
    assert!(aucune.is_empty());

    // EVA-261 : le constat ne se pose ni avant la séance, ni par un tiers ; une fois, le jour même.
    let ins = |e: Uuid| {
        vue.inscriptions
            .iter()
            .find(|i| i.eleve_id == e)
            .unwrap()
            .id
    };
    let compose = ConstaterBody {
        constat: "compose".into(),
    };
    let absent = ConstaterBody {
        constat: "absent".into(),
    };
    let x = ent
        .eva_v4b_constater_for_actor(w.etab, surveillant, PROF, jour(), ins(a), &compose)
        .await;
    assert!(
        matches!(x, Err(EntDbError::SaisieInvalide(_))),
        "avant la séance : {x:?}"
    );
    let x = ent
        .eva_v4b_constater_for_actor(w.etab, w.prof, PROF, d(2031, 10, 28), ins(a), &compose)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    let x = ent
        .eva_v4b_constater_for_actor(
            w.etab,
            surveillant,
            PROF,
            d(2031, 10, 28),
            ins(a),
            &ConstaterBody {
                constat: "note".into(),
            },
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    let x = ent
        .eva_v4b_constater_for_actor(w.etab, surveillant, PROF, d(2031, 11, 5), ins(a), &compose)
        .await;
    assert!(
        matches!(x, Err(EntDbError::SaisieInvalide(_))),
        "trop tard : {x:?}"
    );
    ent.eva_v4b_constater_for_actor(w.etab, surveillant, PROF, d(2031, 10, 28), ins(a), &compose)
        .await
        .unwrap();
    ent.eva_v4b_constater_for_actor(w.etab, surveillant, PROF, d(2031, 10, 28), ins(b), &absent)
        .await
        .unwrap();
    let x = ent
        .eva_v4b_constater_for_actor(w.etab, surveillant, PROF, d(2031, 10, 28), ins(b), &compose)
        .await;
    assert!(
        matches!(x, Err(EntDbError::ConflitDossier(_))),
        "le constat ne change plus : {x:?}"
    );
    // La base le garantit aussi.
    let x = sqlx::query("UPDATE eva_rattrapage_inscription SET constat = 'compose' WHERE etablissement_id = $1 AND id = $2")
        .bind(w.etab)
        .bind(ins(b))
        .execute(ent.pool_verif())
        .await;
    assert!(x.is_err(), "la base refuse la réécriture d'un constat");
    // Une inscription constatée ne se retire plus.
    let x = ent
        .eva_v4b_retirer_inscription_for_actor(w.etab, cast.cpe.user_id, CPE, ins(a))
        .await;
    assert!(matches!(x, Err(EntDbError::ConflitDossier(_))), "{x:?}");

    // CE-81, côté professeur : a « composé, à corriger » ; b absent aussi au rattrapage, reconvocation proposée.
    let vp = ent
        .eva_v4b_inscriptions_evaluation_for_actor(w.etab, w.prof, PROF, jour(), ev)
        .await
        .unwrap();
    let pa = vp.iter().find(|x| x.eleve_id == a).unwrap();
    let pb = vp.iter().find(|x| x.eleve_id == b).unwrap();
    assert!(pa.a_corriger && !pa.reconvocation_proposee);
    assert!(!pb.a_corriger && pb.reconvocation_proposee);
    // Aucune note ni aucun statut de résultat n'a été écrit par la séance ni par le constat ; la convocation reste en cours.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM eva_resultat WHERE etablissement_id = $1 AND evaluation_id = $2 AND statut = 'note'")
        .bind(w.etab)
        .bind(ev)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0);
    let etat: String = sqlx::query_scalar(
        "SELECT etat FROM eva_rattrapage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(w.etab)
    .bind(conv(a))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(etat, "convoque");
    // Événements neutres : identifiants seulement.
    let charges: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM ent_metier_event WHERE etablissement_id = $1 AND type = $2",
    )
    .bind(w.etab)
    .bind(types_v4b::RATTRAPAGE_EFFECTUE)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(charges.len(), 2);
    for c in &charges {
        let mut cles: Vec<&str> = c.as_object().unwrap().keys().map(String::as_str).collect();
        cles.sort_unstable();
        assert_eq!(cles, vec!["evaluation_id", "rattrapage_id"], "{c}");
    }
    // Le professeur d'un autre cours, la famille : rien.
    let x = ent
        .eva_v4b_inscriptions_evaluation_for_actor(
            w.etab,
            cast.parent_lea.user_id,
            "parent",
            jour(),
            ev,
        )
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
}

#[tokio::test]
async fn v4b_echeance_remplacement_et_annulation_de_la_seance() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let (a, b) = (w.eleves_a[0], w.eleves_a[1]);
    let ev = creer(&ent, &w, "DS 2", d(2031, 10, 14), true).await;
    let convs = planifier(&ent, &w, ev, vec![a, b]).await;
    // Une séance après l'échéance (31/10) : l'inscription n'est pas une prolongation déguisée.
    let tard = ent
        .eva_v4b_creer_seance_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            &seance_body(d(2031, 11, 3), None),
        )
        .await
        .unwrap();
    let x = ent
        .eva_v4b_inscrire_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            tard.id,
            &InscrireBody {
                rattrapages: vec![convs[0].id],
            },
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    // Une convocation inconnue ou d'un autre établissement : refus, rien n'est écrit (tout ou rien).
    let s = ent
        .eva_v4b_creer_seance_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            &seance_body(d(2031, 10, 29), None),
        )
        .await
        .unwrap();
    let x = ent
        .eva_v4b_inscrire_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            s.id,
            &InscrireBody {
                rattrapages: vec![convs[0].id, Uuid::new_v4()],
            },
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM eva_rattrapage_inscription WHERE etablissement_id = $1",
    )
    .bind(w.etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0, "tout ou rien");
    // Une convocation à l'évaluation de remplacement ne s'inscrit pas à une séance collective.
    let rempl = ent
        .eva_v4_convoquer_remplacement_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            &PlanifierRattrapageBody {
                evaluation_id: creer(&ent, &w, "Remplacement", d(2031, 10, 15), true).await,
                eleves: vec![w.eleves_a[2]],
                prevu_le: d(2031, 10, 27),
                heure: None,
                lieu: None,
                modalite: None,
                echeance: Some(d(2031, 10, 31)),
                motif: None,
            },
        )
        .await
        .unwrap();
    let x = ent
        .eva_v4b_inscrire_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            s.id,
            &InscrireBody {
                rattrapages: vec![rempl[0].id],
            },
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    // Inscription, retrait, réinscription ; puis annulation : les inscriptions non constatées sont retirées, les
    // convocations restent en cours.
    let det = ent
        .eva_v4b_inscrire_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            s.id,
            &InscrireBody {
                rattrapages: vec![convs[0].id, convs[1].id],
            },
        )
        .await
        .unwrap();
    ent.eva_v4b_retirer_inscription_for_actor(w.etab, w.direction, DIR, det.inscriptions[0].id)
        .await
        .unwrap();
    let x = ent
        .eva_v4b_retirer_inscription_for_actor(w.etab, w.direction, DIR, det.inscriptions[0].id)
        .await;
    assert!(matches!(x, Err(EntDbError::ConflitDossier(_))), "{x:?}");
    ent.eva_v4b_inscrire_for_actor(
        w.etab,
        w.direction,
        DIR,
        jour(),
        s.id,
        &InscrireBody {
            rattrapages: vec![det.inscriptions[0].rattrapage_id],
        },
    )
    .await
    .unwrap();
    let x = ent
        .eva_v4b_annuler_seance_for_actor(
            w.etab,
            w.direction,
            DIR,
            s.id,
            &AnnulerSeanceBody {
                version_attendue: 9,
                motif: "Salle indisponible".into(),
            },
        )
        .await;
    assert!(
        matches!(x, Err(EntDbError::ConflitDossier(_))),
        "version périmée : {x:?}"
    );
    let x = ent
        .eva_v4b_annuler_seance_for_actor(
            w.etab,
            w.direction,
            DIR,
            s.id,
            &AnnulerSeanceBody {
                version_attendue: 1,
                motif: "x".into(),
            },
        )
        .await;
    assert!(
        matches!(x, Err(EntDbError::SaisieInvalide(_))),
        "motif trop court : {x:?}"
    );
    let annulee = ent
        .eva_v4b_annuler_seance_for_actor(
            w.etab,
            w.direction,
            DIR,
            s.id,
            &AnnulerSeanceBody {
                version_attendue: 1,
                motif: "Salle indisponible".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!((annulee.etat.as_str(), annulee.version), ("annulee", 2));
    let actives: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM eva_rattrapage_inscription WHERE etablissement_id = $1 AND seance_id = $2 AND retiree_le IS NULL",
    )
    .bind(w.etab)
    .bind(s.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(actives, 0);
    let etats: Vec<String> = sqlx::query_scalar(
        "SELECT etat FROM eva_rattrapage WHERE etablissement_id = $1 AND evaluation_id = $2",
    )
    .bind(w.etab)
    .bind(ev)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(etats.iter().all(|e| e == "convoque"));
    let x = ent
        .eva_v4b_inscrire_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            s.id,
            &InscrireBody {
                rattrapages: vec![convs[0].id],
            },
        )
        .await;
    assert!(
        matches!(x, Err(EntDbError::ConflitDossier(_))),
        "séance annulée : {x:?}"
    );
    // Gardes en base : ni suppression ni réécriture d'une séance annulée.
    for sql in [
        "DELETE FROM eva_rattrapage_seance WHERE etablissement_id = $1 AND id = $2",
        "UPDATE eva_rattrapage_seance SET etat = 'prevue', motif_annulation = NULL WHERE etablissement_id = $1 AND id = $2",
    ] {
        let x = sqlx::query(sql).bind(w.etab).bind(s.id).execute(ent.pool_verif()).await;
        assert!(x.is_err(), "{sql}");
    }
}

// ───────────────────────── EVA-260 : sujet de rattrapage, surveillant le jour même ─────────────────────────

#[tokio::test]
async fn v4b_sujet_de_rattrapage_visible_du_surveillant_le_jour_meme_seulement() {
    let Some((mut ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.installer_presigner(Presigner::local(b"cle-de-test-v4b-0123456789abcdef0123", 60).unwrap());
    let w = monde_v1(&ent, &cast).await;
    let a = w.eleves_a[0];
    let surveillant = autre_prof(&cast, &w);
    let ev = creer(&ent, &w, "DS 3", d(2031, 10, 14), true).await;
    let convs = planifier(&ent, &w, ev, vec![a]).await;
    // Seul qui saisit dépose ; un genre inconnu, un sujet commun avec des élèves : refusés.
    let x = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            surveillant,
            PROF,
            jour(),
            ev,
            "rattrapage",
            &[],
            &fichier("sujet"),
        )
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    let x = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "brouillon",
            &[],
            &fichier("sujet"),
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    let x = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "commun",
            &[a],
            &fichier("sujet"),
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    let sujet = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "rattrapage",
            &[],
            &fichier("Exercice 1 : ..."),
        )
        .await
        .unwrap();
    let commun = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "commun",
            &[],
            &fichier("Sujet commun"),
        )
        .await
        .unwrap();
    let liste = ent
        .eva_v4b_sujets_evaluation_for_actor(w.etab, w.prof, PROF, jour(), ev)
        .await
        .unwrap();
    assert_eq!(liste.len(), 2);
    // Le professeur obtient un lien ; le surveillant, avant d'être surveillant d'une séance, non.
    ent.eva_v4b_lien_sujet_for_actor(w.etab, w.prof, PROF, jour(), sujet.id)
        .await
        .unwrap();
    let x = ent
        .eva_v4b_lien_sujet_for_actor(w.etab, surveillant, PROF, d(2031, 10, 28), sujet.id)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    let s = ent
        .eva_v4b_creer_seance_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            &seance_body(d(2031, 10, 28), Some(surveillant)),
        )
        .await
        .unwrap();
    let det = ent
        .eva_v4b_inscrire_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            s.id,
            &InscrireBody {
                rattrapages: vec![convs[0].id],
            },
        )
        .await
        .unwrap();
    assert!(det.inscriptions[0].sujet_depose);
    // Le jour de la séance : le sujet de rattrapage, oui ; le sujet commun, non ; la veille et le lendemain, non.
    ent.eva_v4b_lien_sujet_for_actor(w.etab, surveillant, PROF, d(2031, 10, 28), sujet.id)
        .await
        .unwrap();
    for (j, sj) in [
        (d(2031, 10, 28), commun.id),
        (d(2031, 10, 27), sujet.id),
        (d(2031, 10, 29), sujet.id),
    ] {
        let x = ent
            .eva_v4b_lien_sujet_for_actor(w.etab, surveillant, PROF, j, sj)
            .await;
        assert!(matches!(x, Err(EntDbError::Forbidden)), "{j} : {x:?}");
    }
    // Famille, élève, sujet inconnu : interdit (rien ne se devine) ; la direction voit « introuvable ».
    for (u, r) in [
        (cast.parent_lea.user_id, "parent"),
        (cast.parent_lea.user_id, "eleve"),
    ] {
        let x = ent
            .eva_v4b_lien_sujet_for_actor(w.etab, u, r, jour(), sujet.id)
            .await;
        assert!(matches!(x, Err(EntDbError::Forbidden)), "{r} : {x:?}");
    }
    let x = ent
        .eva_v4b_lien_sujet_for_actor(w.etab, surveillant, PROF, jour(), Uuid::new_v4())
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    let x = ent
        .eva_v4b_lien_sujet_for_actor(w.etab, w.direction, DIR, jour(), Uuid::new_v4())
        .await;
    assert!(
        matches!(x, Err(EntDbError::Domain(DomainError::NotFound))),
        "{x:?}"
    );
    // Retrait : plus de lien, plus dans la liste ; la base garde la ligne.
    ent.eva_v4b_retirer_sujet_for_actor(w.etab, w.prof, PROF, jour(), sujet.id)
        .await
        .unwrap();
    let x = ent
        .eva_v4b_lien_sujet_for_actor(w.etab, surveillant, PROF, d(2031, 10, 28), sujet.id)
        .await;
    assert!(
        matches!(x, Err(EntDbError::Domain(DomainError::NotFound))),
        "{x:?}"
    );
    let x = ent
        .eva_v4b_retirer_sujet_for_actor(w.etab, w.prof, PROF, jour(), sujet.id)
        .await;
    assert!(matches!(x, Err(EntDbError::ConflitDossier(_))), "{x:?}");
    assert_eq!(
        ent.eva_v4b_sujets_evaluation_for_actor(w.etab, w.prof, PROF, jour(), ev)
            .await
            .unwrap()
            .len(),
        1
    );
    let x = sqlx::query("DELETE FROM eva_sujet WHERE etablissement_id = $1 AND id = $2")
        .bind(w.etab)
        .bind(sujet.id)
        .execute(ent.pool_verif())
        .await;
    assert!(x.is_err(), "aucune suppression physique d'un sujet");
    // Isolation : un autre établissement ne voit pas le sujet.
    let Some((ent2, cast2)) = labo().await else {
        return;
    };
    let w2 = monde_v1(&ent2, &cast2).await;
    let x = ent2
        .eva_v4b_sujets_evaluation_for_actor(w2.etab, w2.prof, PROF, jour(), ev)
        .await;
    assert!(
        matches!(x, Err(EntDbError::Domain(DomainError::NotFound))),
        "{x:?}"
    );
}

// ───────────────────────── EVA-266, CE-85 : préparation et rappel de la veille ─────────────────────────

#[tokio::test]
async fn v4b_ce85_preparation_sujet_adapte_et_rappel_de_la_veille() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let (a, b, c) = (w.eleves_a[0], w.eleves_a[1], w.eleves_a[2]);
    amenagement(&ent, &w, a, "agrandissement_sujets").await;
    amenagement(&ent, &w, a, "tiers_temps").await;
    amenagement(&ent, &w, b, "tiers_temps").await;
    let ev = creer(&ent, &w, "Contrôle de demain", d(2031, 10, 21), false).await;
    // Module santé fermé : préparation refusée, rappel vide (rien ne se devine).
    let x = ent
        .eva_v4b_preparation_for_actor(w.etab, w.prof, PROF, jour(), ev)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    assert!(ent
        .eva_v4b_rappels_sujets_adaptes_for_actor(w.etab, w.prof, PROF, jour())
        .await
        .unwrap()
        .is_empty());
    ent.activer_module_sante_test(w.etab).await;
    let p = ent
        .eva_v4b_preparation_for_actor(w.etab, w.prof, PROF, jour(), ev)
        .await
        .unwrap();
    let comptes: Vec<(&str, i64)> = p
        .comptes
        .iter()
        .map(|x| (x.code.as_str(), x.eleves))
        .collect();
    assert_eq!(
        comptes,
        vec![("agrandissement_sujets", 1), ("tiers_temps", 2)]
    );
    assert_eq!(p.sujets_adaptes.len(), 1);
    assert_eq!(p.sujets_adaptes[0].eleve_id, a);
    assert_eq!(
        p.sujets_adaptes[0].amenagements,
        vec!["Sujets agrandis".to_string()]
    );
    assert!(!p.sujets_adaptes[0].sujet_joint);
    let json = serde_json::to_string(&p).unwrap().to_lowercase();
    for interdit in ["pap", "pps", "diagnostic", "valeur"] {
        assert!(!json.contains(interdit), "{interdit} dans {json}");
    }
    // CE-85 : la veille, le rappel au professeur, sans nom.
    let r = ent
        .eva_v4b_rappels_sujets_adaptes_for_actor(w.etab, w.prof, PROF, jour())
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].evaluation_id, r[0].eleves_sans_sujet), (ev, 1));
    assert!(
        r[0].message.starts_with("1 élève a un sujet adapté prévu"),
        "{}",
        r[0].message
    );
    // Un autre professeur (pas du cours) ne reçoit rien ; l'avant-veille non plus.
    assert!(ent
        .eva_v4b_rappels_sujets_adaptes_for_actor(w.etab, autre_prof(&cast, &w), PROF, jour())
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .eva_v4b_rappels_sujets_adaptes_for_actor(w.etab, w.prof, PROF, d(2031, 10, 19))
        .await
        .unwrap()
        .is_empty());
    // Sujet adapté : pour au moins un élève du public ; jamais pour un élève hors du public.
    let x = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "adapte",
            &[],
            &fichier("A3"),
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    let x = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "adapte",
            &[w.eleves_d[0]],
            &fichier("A3"),
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    let sa = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "adapte",
            &[a, c],
            &fichier("Sujet en A3"),
        )
        .await
        .unwrap();
    assert_eq!(
        sa.eleves,
        vec![a, c]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    );
    let p = ent
        .eva_v4b_preparation_for_actor(w.etab, w.prof, PROF, jour(), ev)
        .await
        .unwrap();
    assert!(p.sujets_adaptes[0].sujet_joint);
    assert!(ent
        .eva_v4b_rappels_sujets_adaptes_for_actor(w.etab, w.prof, PROF, jour())
        .await
        .unwrap()
        .is_empty());
    // Le sujet adapté retiré : le rappel revient.
    ent.eva_v4b_retirer_sujet_for_actor(w.etab, w.prof, PROF, jour(), sa.id)
        .await
        .unwrap();
    assert_eq!(
        ent.eva_v4b_rappels_sujets_adaptes_for_actor(w.etab, w.prof, PROF, jour())
            .await
            .unwrap()
            .len(),
        1
    );
    // Destinataires en ajout seul.
    let x =
        sqlx::query("DELETE FROM eva_sujet_eleve WHERE etablissement_id = $1 AND sujet_id = $2")
            .bind(w.etab)
            .bind(sa.id)
            .execute(ent.pool_verif())
            .await;
    assert!(x.is_err());
    // La famille : rien.
    let x = ent
        .eva_v4b_preparation_for_actor(w.etab, cast.parent_lea.user_id, "parent", jour(), ev)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
}

// ───────────────────────── EVA-267 : partage avec l'AESH ─────────────────────────

#[tokio::test]
async fn v4b_partage_avec_l_aesh_tant_que_dure_l_accompagnement() {
    let Some((mut ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.installer_presigner(Presigner::local(b"cle-de-test-v4b-0123456789abcdef0123", 60).unwrap());
    let w = monde_v1(&ent, &cast).await;
    let (a, b) = (w.eleves_a[0], w.eleves_a[1]);
    let aesh = cast.compta.user_id; // un membre du personnel affecté comme AESH de a
    let affectation = affecter_aesh(&ent, &w, a, aesh).await;
    let ev0 = creer(&ent, &w, "DS avant le module santé", d(2031, 10, 24), true).await;
    let s_ferme = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev0,
            "commun",
            &[],
            &fichier("s"),
        )
        .await
        .unwrap();
    // Module santé fermé : le partage (donnée d'accompagnement) est refusé.
    let x = ent
        .eva_v4b_partager_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            s_ferme.id,
            &PartagerSujetBody {
                eleve_id: a,
                aesh_user_id: aesh,
            },
        )
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    ent.activer_module_sante_test(w.etab).await;
    let non_annoncee = creer(&ent, &w, "DS non annoncé", d(2031, 10, 24), false).await;
    let ev = creer(&ent, &w, "DS annoncé", d(2031, 10, 24), true).await;
    let s0 = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            non_annoncee,
            "commun",
            &[],
            &fichier("s0"),
        )
        .await
        .unwrap();
    let x = ent
        .eva_v4b_partager_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            s0.id,
            &PartagerSujetBody {
                eleve_id: a,
                aesh_user_id: aesh,
            },
        )
        .await;
    assert!(
        matches!(x, Err(EntDbError::SaisieInvalide(_))),
        "évaluation non annoncée : {x:?}"
    );
    let sujet = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "commun",
            &[],
            &fichier("Sujet"),
        )
        .await
        .unwrap();
    // b n'est pas accompagné par cet AESH ; un sujet adapté non destiné à a ne se partage pas pour a.
    let x = ent
        .eva_v4b_partager_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            sujet.id,
            &PartagerSujetBody {
                eleve_id: b,
                aesh_user_id: aesh,
            },
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    let pour_b = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "adapte",
            &[b],
            &fichier("A3"),
        )
        .await
        .unwrap();
    let x = ent
        .eva_v4b_partager_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            pour_b.id,
            &PartagerSujetBody {
                eleve_id: a,
                aesh_user_id: aesh,
            },
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    // La liste proposée à l'écran : l'élève accompagné et son AESH seulement, pas encore de partage.
    let possibles = ent
        .eva_v4b_partages_possibles_for_actor(w.etab, w.prof, PROF, jour(), sujet.id)
        .await
        .unwrap();
    assert!(
        possibles.len() == 1
            && possibles[0].eleve_id == a
            && possibles[0].aesh_user_id == aesh
            && possibles[0].partage_id.is_none(),
        "{possibles:?}"
    );
    // Avant tout partage : l'AESH ne voit rien et n'obtient aucun lien.
    assert!(ent
        .eva_v4b_sujets_aesh_for_actor(w.etab, aesh, COMPTA, jour())
        .await
        .unwrap()
        .is_empty());
    let x = ent
        .eva_v4b_lien_sujet_for_actor(w.etab, aesh, COMPTA, jour(), sujet.id)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    let p = ent
        .eva_v4b_partager_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            sujet.id,
            &PartagerSujetBody {
                eleve_id: a,
                aesh_user_id: aesh,
            },
        )
        .await
        .unwrap();
    let x = ent
        .eva_v4b_partager_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            sujet.id,
            &PartagerSujetBody {
                eleve_id: a,
                aesh_user_id: aesh,
            },
        )
        .await;
    assert!(
        matches!(x, Err(EntDbError::ConflitDossier(_))),
        "doublon : {x:?}"
    );
    let vus = ent
        .eva_v4b_sujets_aesh_for_actor(w.etab, aesh, COMPTA, jour())
        .await
        .unwrap();
    assert_eq!(
        vus.iter()
            .map(|v| (v.sujet_id, v.eleve_id))
            .collect::<Vec<_>>(),
        vec![(sujet.id, a)]
    );
    ent.eva_v4b_lien_sujet_for_actor(w.etab, aesh, COMPTA, jour(), sujet.id)
        .await
        .unwrap();
    // Un autre membre du personnel (sans partage) : non.
    let x = ent
        .eva_v4b_lien_sujet_for_actor(w.etab, cast.cpe.user_id, CPE, jour(), sujet.id)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    // Fin de l'accompagnement : fin de l'accès le jour même, sans rien retirer.
    sqlx::query("UPDATE ent_aesh_affectation SET date_fin = '2031-10-21' WHERE etablissement_id = $1 AND id = $2")
        .bind(w.etab)
        .bind(affectation)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .eva_v4b_sujets_aesh_for_actor(w.etab, aesh, COMPTA, d(2031, 10, 22))
        .await
        .unwrap()
        .is_empty());
    let x = ent
        .eva_v4b_lien_sujet_for_actor(w.etab, aesh, COMPTA, d(2031, 10, 22), sujet.id)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    // Le jour d'avant, encore accompagné : retrait du partage par le professeur, puis plus rien.
    ent.eva_v4b_retirer_partage_for_actor(w.etab, w.prof, PROF, jour(), p.id)
        .await
        .unwrap();
    assert!(ent
        .eva_v4b_sujets_aesh_for_actor(w.etab, aesh, COMPTA, jour())
        .await
        .unwrap()
        .is_empty());
    let x = ent
        .eva_v4b_retirer_partage_for_actor(w.etab, w.prof, PROF, jour(), p.id)
        .await;
    assert!(matches!(x, Err(EntDbError::ConflitDossier(_))), "{x:?}");
}

// ───────────────────────── EVA-268, CE-84 : conflits d'accompagnement ─────────────────────────

#[tokio::test]
async fn v4b_ce84_deux_evaluations_simultanees_d_eleves_accompagnes_par_le_meme_aesh() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let (a, b) = (w.eleves_a[0], w.eleves_a[1]);
    let aesh = cast.compta.user_id;
    affecter_aesh(&ent, &w, a, aesh).await;
    affecter_aesh(&ent, &w, b, aesh).await;
    ent.activer_module_sante_test(w.etab).await;
    let prof_fr = prof_du_cours(&ent, &w, w.cours_fr).await;
    let jeudi = d(2031, 10, 23);
    // Maths 10 h – 11 h, français 10 h 30 – 11 h 30 : chevauchement ; un vendredi sans chevauchement.
    seance_edt(
        &ent,
        &w,
        w.cours_maths,
        w.prof,
        w.maths,
        jeudi,
        "10:00",
        "11:00",
    )
    .await;
    seance_edt(
        &ent, &w, w.cours_fr, prof_fr, w.francais, jeudi, "10:30", "11:30",
    )
    .await;
    let vendredi = d(2031, 10, 24);
    seance_edt(
        &ent,
        &w,
        w.cours_maths,
        w.prof,
        w.maths,
        vendredi,
        "08:00",
        "09:00",
    )
    .await;
    seance_edt(
        &ent, &w, w.cours_fr, prof_fr, w.francais, vendredi, "09:00", "10:00",
    )
    .await;
    let ev_m = creer(&ent, &w, "DS maths", jeudi, true).await;
    let ev_f = creer_par(&ent, &w, prof_fr, w.cours_fr, "DS français", jeudi, false).await;
    creer(&ent, &w, "DS maths ven.", vendredi, true).await;
    creer_par(
        &ent,
        &w,
        prof_fr,
        w.cours_fr,
        "DS français ven.",
        vendredi,
        true,
    )
    .await;
    let plage = (d(2031, 10, 20), d(2031, 10, 31));
    // La direction voit le conflit du jeudi, une fois (pas celui du vendredi : horaires disjoints).
    let c = ent
        .eva_v4b_conflits_accompagnement_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            plage.0,
            plage.1,
        )
        .await
        .unwrap();
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0].date, jeudi);
    assert_eq!(c[0].aesh_user_id, aesh);
    let evs: std::collections::BTreeSet<Uuid> = [c[0].a.evaluation_id, c[0].b.evaluation_id]
        .into_iter()
        .collect();
    assert_eq!(evs, [ev_m, ev_f].into_iter().collect());
    assert_ne!(c[0].a.eleve_id, c[0].b.eleve_id);
    assert!(c[0].message.contains("décaler"), "{}", c[0].message);
    // Les deux professeurs le voient, mais chacun de son seul côté (S1, E1 de la contre-revue) : l'autre cours, son
    // élève accompagné et son évaluation (le français n'est pas annoncé) n'existent pas pour lui ; date et horaires restent.
    for (u, r, sienne, cours) in [
        (w.prof, PROF, ev_m, w.cours_maths),
        (prof_fr, PROF, ev_f, w.cours_fr),
    ] {
        let c = ent
            .eva_v4b_conflits_accompagnement_for_actor(w.etab, u, r, jour(), plage.0, plage.1)
            .await
            .unwrap();
        assert_eq!(c.len(), 1, "{u}");
        let (mien, autre) = if c[0].a.evaluation_id == sienne {
            (&c[0].a, &c[0].b)
        } else {
            (&c[0].b, &c[0].a)
        };
        assert_eq!((mien.evaluation_id, mien.cours_id), (sienne, cours));
        assert_ne!(mien.eleve_id, Uuid::nil());
        assert_eq!(
            (autre.evaluation_id, autre.cours_id, autre.eleve_id),
            (Uuid::nil(), Uuid::nil(), Uuid::nil()),
            "le professeur de {cours} ne reçoit ni l'élève, ni le cours, ni l'évaluation de l'autre côté"
        );
        assert!(autre.debut < autre.fin);
    }
    // L'AESH ne le voit pas tant que le français n'est pas annoncé (une évaluation non annoncée n'existe pas pour lui).
    let c = ent
        .eva_v4b_conflits_accompagnement_for_actor(w.etab, aesh, COMPTA, jour(), plage.0, plage.1)
        .await
        .unwrap();
    assert!(c.is_empty(), "{c:?}");
    sqlx::query(
        "UPDATE eva_evaluation SET annoncee = true WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(w.etab)
    .bind(ev_f)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let c = ent
        .eva_v4b_conflits_accompagnement_for_actor(w.etab, aesh, COMPTA, jour(), plage.0, plage.1)
        .await
        .unwrap();
    assert_eq!(c.len(), 1);
    // Un membre du personnel sans lien : rien ; la famille : interdit ; plage trop longue : refus.
    let c = ent
        .eva_v4b_conflits_accompagnement_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            plage.0,
            plage.1,
        )
        .await
        .unwrap();
    assert!(c.is_empty());
    let x = ent
        .eva_v4b_conflits_accompagnement_for_actor(
            w.etab,
            cast.parent_lea.user_id,
            "parent",
            jour(),
            plage.0,
            plage.1,
        )
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    let x = ent
        .eva_v4b_conflits_accompagnement_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            d(2031, 9, 1),
            d(2031, 12, 1),
        )
        .await;
    assert!(matches!(x, Err(EntDbError::SaisieInvalide(_))), "{x:?}");
    // Un seul élève accompagné : plus de conflit.
    sqlx::query("UPDATE ent_aesh_affectation SET date_fin = '2031-10-22' WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(w.etab)
        .bind(b)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let c = ent
        .eva_v4b_conflits_accompagnement_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            plage.0,
            plage.1,
        )
        .await
        .unwrap();
    assert!(c.is_empty(), "{c:?}");
}

// ───────────────────────── Correctifs de la contre-revue (S2 à S5) ─────────────────────────

async fn fermer_module_sante(ent: &PgEnt, w: &W) {
    // Socle 34, lot S1 : le module se ferme en revenant en N-0 (l'ancien booléen n'est plus lu).
    ent.sante_niveau_labo(w.etab, false).await.unwrap();
}

/// S2, S2 bis (M1) : le module santé fermé APRÈS un partage ; l'AESH ne liste plus le sujet et n'obtient plus de lien,
/// le professeur ne lit plus les destinataires du sujet adapté (donnée d'accompagnement).
#[tokio::test]
async fn v4b_s2_module_sante_ferme_apres_partage_plus_de_sujet_aesh_ni_destinataires() {
    let Some((mut ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.installer_presigner(Presigner::local(b"cle-de-test-v4b-0123456789abcdef0123", 60).unwrap());
    let w = monde_v1(&ent, &cast).await;
    let a = w.eleves_a[0];
    let aesh = cast.compta.user_id;
    affecter_aesh(&ent, &w, a, aesh).await;
    ent.activer_module_sante_test(w.etab).await;
    let ev = creer(&ent, &w, "DS partagé", d(2031, 10, 24), true).await;
    let sa = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "adapte",
            &[a],
            &fichier("Sujet en A3"),
        )
        .await
        .unwrap();
    ent.eva_v4b_partager_sujet_for_actor(
        w.etab,
        w.prof,
        PROF,
        jour(),
        sa.id,
        &PartagerSujetBody {
            eleve_id: a,
            aesh_user_id: aesh,
        },
    )
    .await
    .unwrap();
    // Module actif : l'AESH liste et ouvre le sujet ; le professeur lit les destinataires.
    assert_eq!(
        ent.eva_v4b_sujets_aesh_for_actor(w.etab, aesh, COMPTA, jour())
            .await
            .unwrap()
            .len(),
        1
    );
    ent.eva_v4b_lien_sujet_for_actor(w.etab, aesh, COMPTA, jour(), sa.id)
        .await
        .unwrap();
    let liste = ent
        .eva_v4b_sujets_evaluation_for_actor(w.etab, w.prof, PROF, jour(), ev)
        .await
        .unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].eleves, vec![a]);
    // Le module se ferme : plus rien pour l'AESH, plus de destinataires pour le professeur (le sujet reste listé).
    fermer_module_sante(&ent, &w).await;
    assert!(ent
        .eva_v4b_sujets_aesh_for_actor(w.etab, aesh, COMPTA, jour())
        .await
        .unwrap()
        .is_empty());
    let x = ent
        .eva_v4b_lien_sujet_for_actor(w.etab, aesh, COMPTA, jour(), sa.id)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    let liste = ent
        .eva_v4b_sujets_evaluation_for_actor(w.etab, w.prof, PROF, jour(), ev)
        .await
        .unwrap();
    assert_eq!(liste.len(), 1);
    assert!(liste[0].eleves.is_empty(), "{:?}", liste[0].eleves);
    // Le professeur du cours garde son lien (le sujet n'est pas une donnée d'accompagnement en soi).
    ent.eva_v4b_lien_sujet_for_actor(w.etab, w.prof, PROF, jour(), sa.id)
        .await
        .unwrap();
}

/// S3 (M2) : une convocation déplacée par V4 après son inscription à une séance ne se constate plus à cette séance.
#[tokio::test]
async fn v4b_s3_constat_refuse_si_la_convocation_a_ete_deplacee_depuis_l_inscription() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let (a, b) = (w.eleves_a[0], w.eleves_a[1]);
    let surveillant = autre_prof(&cast, &w);
    let ev = creer(&ent, &w, "DS déplacé", d(2031, 10, 14), true).await;
    let convs = planifier(&ent, &w, ev, vec![a, b]).await;
    let conv = |e: Uuid| convs.iter().find(|c| c.eleve_id == e).unwrap().id;
    let s = ent
        .eva_v4b_creer_seance_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            &seance_body(d(2031, 10, 28), Some(surveillant)),
        )
        .await
        .unwrap();
    let det = ent
        .eva_v4b_inscrire_for_actor(
            w.etab,
            cast.cpe.user_id,
            CPE,
            jour(),
            s.id,
            &InscrireBody {
                rattrapages: vec![conv(a), conv(b)],
            },
        )
        .await
        .unwrap();
    let ins = |e: Uuid| {
        det.inscriptions
            .iter()
            .find(|i| i.eleve_id == e)
            .unwrap()
            .id
    };
    // Le professeur déplace la convocation de a au 30/10 par V4 ; l'inscription au 28/10 reste active.
    let version: i32 = sqlx::query_scalar(
        "SELECT version FROM eva_rattrapage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(w.etab)
    .bind(conv(a))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.eva_v4_deplacer_rattrapage_for_actor(
        w.etab,
        w.prof,
        PROF,
        jour(),
        conv(a),
        &DeplacerRattrapageBody {
            prevu_le: d(2031, 10, 30),
            heure: Some(h(9, 0)),
            lieu: None,
            modalite: None,
            echeance: Some(d(2031, 10, 31)),
            version_attendue: version,
            motif: None,
        },
    )
    .await
    .unwrap();
    let compose = ConstaterBody {
        constat: "compose".into(),
    };
    let absent = ConstaterBody {
        constat: "absent".into(),
    };
    // Le 28/10, le surveillant ne peut plus constater « absent » pour a (fait faux) ; b se constate normalement.
    let x = ent
        .eva_v4b_constater_for_actor(w.etab, surveillant, PROF, d(2031, 10, 28), ins(a), &absent)
        .await;
    assert!(matches!(x, Err(EntDbError::ConflitDossier(_))), "{x:?}");
    ent.eva_v4b_constater_for_actor(w.etab, surveillant, PROF, d(2031, 10, 28), ins(b), &compose)
        .await
        .unwrap();
    let constat: Option<String> = sqlx::query_scalar(
        "SELECT constat FROM eva_rattrapage_inscription WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(w.etab)
    .bind(ins(a))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        constat, None,
        "aucun constat posé sur la convocation déplacée"
    );
}

/// S4 (M3) : un surveillant dont l'accès à l'établissement est fermé n'est pas désigné.
#[tokio::test]
async fn v4b_s4_surveillant_a_acces_ferme_refuse() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let surveillant = autre_prof(&cast, &w);
    // Accès ouvert : accepté.
    ent.eva_v4b_creer_seance_for_actor(
        w.etab,
        cast.cpe.user_id,
        CPE,
        jour(),
        &seance_body(d(2031, 10, 28), Some(surveillant)),
    )
    .await
    .unwrap();
    for etat in ["suspendu", "ferme"] {
        sqlx::query(
            "UPDATE ent_membership SET etat = $3, etat_motif = 'fin_contrat' WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(w.etab)
        .bind(surveillant)
        .bind(etat)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        let x = ent
            .eva_v4b_creer_seance_for_actor(
                w.etab,
                cast.cpe.user_id,
                CPE,
                jour(),
                &seance_body(d(2031, 10, 29), Some(surveillant)),
            )
            .await;
        assert!(
            matches!(x, Err(EntDbError::SaisieInvalide(_))),
            "{etat} : {x:?}"
        );
    }
}

/// S5 (M4, point 1) : la direction (`notes.corriger`) retire un partage fait à tort par le professeur ; un professeur
/// d'un autre cours, non.
#[tokio::test]
async fn v4b_s5_la_direction_retire_un_partage_aesh() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let a = w.eleves_a[0];
    let aesh = cast.compta.user_id;
    affecter_aesh(&ent, &w, a, aesh).await;
    ent.activer_module_sante_test(w.etab).await;
    let ev = creer(&ent, &w, "DS partagé à tort", d(2031, 10, 24), true).await;
    let sujet = ent
        .eva_v4b_deposer_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            ev,
            "commun",
            &[],
            &fichier("Sujet"),
        )
        .await
        .unwrap();
    let p = ent
        .eva_v4b_partager_sujet_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            sujet.id,
            &PartagerSujetBody {
                eleve_id: a,
                aesh_user_id: aesh,
            },
        )
        .await
        .unwrap();
    let x = ent
        .eva_v4b_retirer_partage_for_actor(w.etab, autre_prof(&cast, &w), PROF, jour(), p.id)
        .await;
    assert!(matches!(x, Err(EntDbError::Forbidden)), "{x:?}");
    ent.eva_v4b_retirer_partage_for_actor(w.etab, w.direction, DIR, jour(), p.id)
        .await
        .unwrap();
    assert!(ent
        .eva_v4b_sujets_aesh_for_actor(w.etab, aesh, COMPTA, jour())
        .await
        .unwrap()
        .is_empty());
    let retire_par: Option<Uuid> = sqlx::query_scalar(
        "SELECT retire_par FROM eva_sujet_partage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(w.etab)
    .bind(p.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(retire_par, Some(w.direction));
}
