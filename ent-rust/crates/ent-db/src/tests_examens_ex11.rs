//! Socle 38 examens, lot EX11 : habilitations, situations de CCF, grille, PV, remplacement, chef-d'œuvre, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex11::{
    CritereGrille, EvaluationCcf, NouvelleHabilitation, NouvelleSituation, PointsCritere,
};
use crate::examens_ex2::{CiblePublic, NouvelleEpreuve, NouvelleSession};
use crate::service::{EntDbError, RefusMetier};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

#[tokio::test]
async fn ex11_ccf_habilitation_grille_pv_remplacement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, cpe, par, prof, dir) = (
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.prof.user_id,
        cast.direction.user_id,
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
    let t0 = DateTime::<Utc>::from_naive_utc_and_offset(jour.and_hms_opt(9, 0, 0).unwrap(), Utc);
    let sid = ent
        .examens_session_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleSession {
                annee_id: None,
                nature: "interne".into(),
                gabarit_code: None,
                titre: format!("CC-{}", &Uuid::new_v4().simple().to_string()[..8]),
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
                libelle: "EPS CCF".into(),
                nature: "pratique".into(),
                debut: t0,
                duree_minutes: 60,
                materiel: None,
                anonymat: None,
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
    let cands = ent
        .examens_candidats_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    let (c_lea, c_tom) = (
        cands.iter().find(|c| c.eleve_id == lea).unwrap().id,
        cands.iter().find(|c| c.eleve_id == tom).unwrap().id,
    );

    // Habilitations : direction seule.
    let hab = |u: Uuid, d: &str| NouvelleHabilitation {
        user_id: u,
        discipline: d.into(),
        valide_du: jour - chrono::Days::new(1 + (Uuid::new_v4().as_u128() % 3000) as u64),
        valide_au: None,
    };
    assert!(interdit(
        ent.examens_ccf_habilitation_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            hab(prof, "eps")
        )
        .await
    ));
    assert!(
        refus(
            ent.examens_ccf_habilitation_ajouter_for_actor(etab, dir, "direction", hab(par, "eps"))
                .await
        ),
        "un parent n'est pas habilité"
    );
    assert!(refus(
        ent.examens_ccf_habilitation_ajouter_for_actor(etab, dir, "direction", hab(prof, "EPS !"))
            .await
    ));
    ent.examens_ccf_habilitation_ajouter_for_actor(etab, dir, "direction", hab(prof, "eps"))
        .await
        .unwrap();

    // Situation : un évaluateur sans habilitation est refusé ; la grille est obligatoire.
    let grille = || {
        vec![
            CritereGrille {
                libelle: "Motricité".into(),
                maximum: 10.0,
            },
            CritereGrille {
                libelle: "Méthode".into(),
                maximum: 10.0,
            },
        ]
    };
    let sit = |evals: Vec<Uuid>, criteres: Vec<CritereGrille>, remplace: Option<Uuid>| {
        NouvelleSituation {
            genre: None,
            libelle: "Course de demi-fond".into(),
            discipline: "eps".into(),
            prevue_le: t0,
            remplace_id: remplace,
            criteres,
            evaluateurs: evals,
        }
    };
    assert!(
        conflit(
            ent.examens_ccf_situation_creer_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                sit(vec![cpe], grille(), None)
            )
            .await
        ),
        "situation sans habilitation refusée"
    );
    assert!(refus(
        ent.examens_ccf_situation_creer_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            sit(vec![prof], vec![], None)
        )
        .await
    ));
    assert!(
        interdit(
            ent.examens_ccf_situation_creer_for_actor(
                etab,
                cpe,
                "cpe",
                ep,
                sit(vec![prof], grille(), None)
            )
            .await
        ),
        "ni gestion ni évaluateur"
    );
    let s1 = ent
        .examens_ccf_situation_creer_for_actor(
            etab,
            prof,
            "prof",
            ep,
            sit(vec![prof], grille(), None),
        )
        .await
        .unwrap();
    let crit: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_exa_ccf_critere WHERE situation_id = $1 ORDER BY ordre",
    )
    .bind(s1)
    .fetch_all(pool)
    .await
    .unwrap();
    let pts = |a: f64, b: f64| {
        vec![
            PointsCritere {
                critere_id: crit[0],
                points: a,
            },
            PointsCritere {
                critere_id: crit[1],
                points: b,
            },
        ]
    };
    let ev = |s: &str, p: Vec<PointsCritere>, m: Option<&str>| EvaluationCcf {
        statut: s.into(),
        points: p,
        motif: m.map(Into::into),
    };

    // Évaluation : évaluateur seul ; grille complète ; note calculée ; absence justifiée avec motif.
    assert!(
        interdit(
            ent.examens_ccf_evaluer_for_actor(
                etab,
                adm,
                "administratif",
                s1,
                c_lea,
                ev("evalue", pts(5.0, 5.0), None)
            )
            .await
        ),
        "la gestion n'évalue pas à la place"
    );
    assert!(refus(
        ent.examens_ccf_evaluer_for_actor(
            etab,
            prof,
            "prof",
            s1,
            c_lea,
            ev(
                "evalue",
                vec![PointsCritere {
                    critere_id: crit[0],
                    points: 5.0
                }],
                None
            )
        )
        .await
    ));
    assert!(refus(
        ent.examens_ccf_evaluer_for_actor(
            etab,
            prof,
            "prof",
            s1,
            c_lea,
            ev("evalue", pts(11.0, 5.0), None)
        )
        .await
    ));
    assert!(
        refus(
            ent.examens_ccf_evaluer_for_actor(
                etab,
                prof,
                "prof",
                s1,
                c_tom,
                ev("absent_justifie", vec![], None)
            )
            .await
        ),
        "motif obligatoire"
    );
    assert_eq!(
        ent.examens_ccf_evaluer_for_actor(
            etab,
            prof,
            "prof",
            s1,
            c_lea,
            ev("evalue", pts(5.0, 4.0), None)
        )
        .await
        .unwrap(),
        Some(9.0)
    );
    assert_eq!(
        ent.examens_ccf_evaluer_for_actor(
            etab,
            prof,
            "prof",
            s1,
            c_lea,
            ev("evalue", pts(8.0, 7.0), None)
        )
        .await
        .unwrap(),
        Some(15.0),
        "correction avant PV"
    );
    // Grille incomplète : pas de PV.
    assert!(
        conflit(
            ent.examens_ccf_pv_arreter_for_actor(etab, adm, "administratif", s1)
                .await
        ),
        "Tom n'est pas évalué"
    );
    ent.examens_ccf_evaluer_for_actor(
        etab,
        prof,
        "prof",
        s1,
        c_tom,
        ev(
            "absent_justifie",
            vec![],
            Some("Certificat présenté au secrétariat"),
        ),
    )
    .await
    .unwrap();
    assert!(
        conflit(
            ent.examens_ccf_pv_arreter_for_actor(etab, adm, "administratif", s1)
                .await
        ),
        "absence justifiée sans remplacement"
    );

    // Remplacement : Tom est évalué dans la situation de remplacement ; une seule note retenue par lignée.
    let s2 = ent
        .examens_ccf_situation_creer_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            sit(vec![prof], grille(), Some(s1)),
        )
        .await
        .unwrap();
    let crit2: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_exa_ccf_critere WHERE situation_id = $1 ORDER BY ordre",
    )
    .bind(s2)
    .fetch_all(pool)
    .await
    .unwrap();
    let pts2 = |a: f64, b: f64| {
        vec![
            PointsCritere {
                critere_id: crit2[0],
                points: a,
            },
            PointsCritere {
                critere_id: crit2[1],
                points: b,
            },
        ]
    };
    assert!(
        conflit(
            ent.examens_ccf_evaluer_for_actor(
                etab,
                prof,
                "prof",
                s2,
                c_lea,
                ev("evalue", pts2(9.0, 9.0), None)
            )
            .await
        ),
        "Léa a déjà une note retenue : le remplacement ne la double pas"
    );
    assert_eq!(
        ent.examens_ccf_evaluer_for_actor(
            etab,
            prof,
            "prof",
            s2,
            c_tom,
            ev("evalue", pts2(6.0, 6.0), None)
        )
        .await
        .unwrap(),
        Some(12.0)
    );
    ent.examens_ccf_pv_arreter_for_actor(etab, adm, "administratif", s2)
        .await
        .unwrap();
    let emp = ent
        .examens_ccf_pv_arreter_for_actor(etab, adm, "administratif", s1)
        .await
        .unwrap();
    assert_eq!(emp.len(), 64);

    // PV : figé, signé par chaque évaluateur, transmission déclarée seulement après signatures.
    assert!(conflit(
        ent.examens_ccf_pv_arreter_for_actor(etab, adm, "administratif", s1)
            .await
    ));
    assert!(
        conflit(
            ent.examens_ccf_evaluer_for_actor(
                etab,
                prof,
                "prof",
                s1,
                c_lea,
                ev("evalue", pts(1.0, 1.0), None)
            )
            .await
        ),
        "PV arrêté : plus de correction"
    );
    assert!(
        sqlx::query("UPDATE ent_exa_ccf_evaluation SET note = 1 WHERE situation_id = $1")
            .bind(s1)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        conflit(
            ent.examens_ccf_transmission_declarer_for_actor(etab, adm, "administratif", s1)
                .await
        ),
        "non signé"
    );
    assert!(
        interdit(
            ent.examens_ccf_pv_signer_for_actor(etab, cpe, "cpe", s1)
                .await
        ),
        "pas évaluateur"
    );
    ent.examens_ccf_pv_signer_for_actor(etab, prof, "prof", s1)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_ccf_pv_signer_for_actor(etab, prof, "prof", s1)
            .await
    ));
    assert!(interdit(
        ent.examens_ccf_transmission_declarer_for_actor(etab, prof, "prof", s1)
            .await
    ));
    ent.examens_ccf_transmission_declarer_for_actor(etab, adm, "administratif", s1)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_ccf_transmission_declarer_for_actor(etab, adm, "administratif", s1)
            .await
    ));
    let t = ent
        .examens_ccf_tableau_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert!(
        t.len() == 2
            && t.iter().all(|x| x.etat == "pv_arrete")
            && t.iter().any(|x| x.id == s1
                && x.signatures == vec![prof]
                && x.transmission_declaree_le.is_some())
    );
    assert!(interdit(
        ent.examens_ccf_tableau_for_actor(etab, par, "parent", ep)
            .await
    ));

    // Chef-d'œuvre : moyenne 50/50 affichée quand les deux notes existent.
    let co = |g: &str| NouvelleSituation {
        genre: Some(g.into()),
        ..sit(vec![prof], grille(), None)
    };
    let ep2 = ent
        .examens_epreuve_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            NouvelleEpreuve {
                matiere_id: None,
                libelle: "Chef-d'œuvre".into(),
                nature: "oral".into(),
                debut: t0 + Duration::hours(2),
                duree_minutes: 30,
                materiel: None,
                anonymat: None,
            },
        )
        .await
        .unwrap();
    ent.examens_public_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ep2,
        CiblePublic {
            niveau_id: None,
            classe_id: None,
            groupe_id: None,
            eleve_id: Some(lea),
        },
    )
    .await
    .unwrap();
    let c2 = ent
        .examens_candidats_for_actor(etab, adm, "administratif", ep2)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.eleve_id == lea)
        .unwrap()
        .id;
    let sa = ent
        .examens_ccf_situation_creer_for_actor(
            etab,
            adm,
            "administratif",
            ep2,
            co("chef_oeuvre_elaboration"),
        )
        .await
        .unwrap();
    let so = ent
        .examens_ccf_situation_creer_for_actor(
            etab,
            adm,
            "administratif",
            ep2,
            co("chef_oeuvre_oral"),
        )
        .await
        .unwrap();
    for (s, a, b) in [(sa, 7.0, 7.0), (so, 10.0, 10.0)] {
        let cr: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_exa_ccf_critere WHERE situation_id = $1 ORDER BY ordre",
        )
        .bind(s)
        .fetch_all(pool)
        .await
        .unwrap();
        let p = vec![
            PointsCritere {
                critere_id: cr[0],
                points: a,
            },
            PointsCritere {
                critere_id: cr[1],
                points: b,
            },
        ];
        ent.examens_ccf_evaluer_for_actor(
            etab,
            prof,
            "prof",
            s,
            c2,
            EvaluationCcf {
                statut: "evalue".into(),
                points: p,
                motif: None,
            },
        )
        .await
        .unwrap();
    }
    let c = ent
        .examens_ccf_chef_oeuvre_for_actor(etab, adm, "administratif", lea)
        .await
        .unwrap();
    assert_eq!(
        (c.elaboration, c.oral, c.moyenne_affichee),
        (Some(14.0), Some(20.0), Some(17.0))
    );
    assert!(interdit(
        ent.examens_ccf_chef_oeuvre_for_actor(etab, par, "parent", lea)
            .await
    ));
}
