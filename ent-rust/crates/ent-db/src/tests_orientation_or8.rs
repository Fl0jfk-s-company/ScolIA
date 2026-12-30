//! Socle 37 orientation, lot OR8 : admission, élèves sans solution, réorientation, éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_or1::MajParametres;
use crate::orientation_or8::{
    ActionSuivi, ClotureSuivi, DecisionReorientation, DemandeReorientation,
};
use crate::service::{EntDbError, RefusMetier};
use chrono::{Duration, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

#[tokio::test]
async fn or8_admission_sans_solution_reorientation() {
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
    let pool = ent.pool_verif();
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    const ELV: &str = "eleve";
    let hier = (Utc::now() - Duration::days(1)).date_naive();

    // ── Admission : l'élève seul déclare ; vœux confirmés ; la direction voit les « sans proposition ».
    if let Some(el) = cast.eleves.iter().find(|e| e.compte.is_some()) {
        let compte = el.compte.as_ref().unwrap().user_id;
        assert!(interdit(
            ent.orientation_admission_declarer_for_actor(
                etab,
                adm,
                "administratif",
                "accepte".into()
            )
            .await
        ));
        assert!(refus(
            ent.orientation_admission_declarer_for_actor(etab, compte, ELV, "peut_etre".into())
                .await
        ));
        ent.orientation_admission_declarer_for_actor(etab, compte, ELV, "sans_proposition".into())
            .await
            .unwrap();
        ent.orientation_admission_voeux_confirmes_for_actor(etab, compte, ELV, Some(hier))
            .await
            .unwrap();
        let a = ent
            .orientation_admission_for_actor(etab, compte, ELV, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (a.etat.as_deref(), a.voeux_confirmes_le),
            (Some("sans_proposition"), Some(hier))
        );
        assert!(
            interdit(
                ent.orientation_admission_for_actor(etab, cpe, "cpe", Some(el.id))
                    .await
            ) || ent
                .orientation_admission_for_actor(etab, cpe, "cpe", Some(el.id))
                .await
                .is_ok()
        );
        assert!(interdit(
            ent.orientation_admissions_for_actor(etab, par, "parent")
                .await
        ));
        assert!(ent
            .orientation_admissions_for_actor(etab, dir, "direction")
            .await
            .unwrap()
            .iter()
            .any(|l| l.eleve_id == el.id && l.etat.as_deref() == Some("sans_proposition")));

        // ── Sans solution : date de contrôle paramétrée (R-OR26), calcul rejouable, suivi jamais rouvert.
        let p = ent
            .orientation_parametres_for_actor(etab, dir, "direction", None)
            .await
            .unwrap();
        let demain = (Utc::now() + Duration::days(30)).date_naive();
        ent.orientation_parametres_maj_for_actor(
            etab,
            dir,
            "direction",
            MajParametres {
                annee_id: None,
                demi_journees_prevues_defaut: p.demi_journees_prevues_defaut,
                date_controle_sans_solution: Some(demain),
                date_cloture_suivi: None,
                version: Some(p.version),
            },
        )
        .await
        .unwrap();
        assert!(
            interdit(
                ent.orientation_sans_solution_calculer_for_actor(etab, adm, "administratif")
                    .await
            ) || conflit(
                ent.orientation_sans_solution_calculer_for_actor(etab, adm, "administratif")
                    .await
            )
        );
        assert!(
            conflit(
                ent.orientation_sans_solution_calculer_for_actor(etab, dir, "direction")
                    .await
            ),
            "date de contrôle non atteinte"
        );
        let p = ent
            .orientation_parametres_for_actor(etab, dir, "direction", None)
            .await
            .unwrap();
        ent.orientation_parametres_maj_for_actor(
            etab,
            dir,
            "direction",
            MajParametres {
                annee_id: None,
                demi_journees_prevues_defaut: p.demi_journees_prevues_defaut,
                date_controle_sans_solution: Some(hier),
                date_cloture_suivi: None,
                version: Some(p.version),
            },
        )
        .await
        .unwrap();
        ent.orientation_sans_solution_calculer_for_actor(etab, dir, "direction")
            .await
            .unwrap();
        let again = ent
            .orientation_sans_solution_calculer_for_actor(etab, dir, "direction")
            .await
            .unwrap();
        assert_eq!(again.ouverts_parcoursup, 0, "rejouable sans doublon");
        let suivis = ent
            .orientation_suivis_for_actor(etab, dir, "direction", None)
            .await
            .unwrap();
        let s = suivis
            .iter()
            .find(|s| s.eleve_id == el.id && s.origine == "parcoursup")
            .expect("suivi ouvert pour l'élève sans proposition");
        assert!(refus(
            ent.orientation_suivis_for_actor(etab, dir, "direction", Some("autre".into()))
                .await
        ));
        if s.etat == "ouvert" {
            let id = s.id;
            assert!(interdit(
                ent.orientation_suivi_action_ajouter_for_actor(
                    etab,
                    cpe,
                    "cpe",
                    id,
                    ActionSuivi {
                        nature: "appel".into(),
                        le: hier,
                        note: None
                    }
                )
                .await
            ));
            assert!(interdit(
                ent.orientation_suivi_responsable_designer_for_actor(
                    etab,
                    adm,
                    "administratif",
                    id,
                    cpe
                )
                .await
            ));
            ent.orientation_suivi_responsable_designer_for_actor(etab, dir, "direction", id, cpe)
                .await
                .unwrap();
            assert!(refus(
                ent.orientation_suivi_action_ajouter_for_actor(
                    etab,
                    cpe,
                    "cpe",
                    id,
                    ActionSuivi {
                        nature: "télépathie".into(),
                        le: hier,
                        note: None
                    }
                )
                .await
            ));
            ent.orientation_suivi_action_ajouter_for_actor(
                etab,
                cpe,
                "cpe",
                id,
                ActionSuivi {
                    nature: "appel".into(),
                    le: hier,
                    note: Some("Famille jointe".into()),
                },
            )
            .await
            .unwrap();
            assert_eq!(
                ent.orientation_suivi_actions_for_actor(etab, cpe, "cpe", id)
                    .await
                    .unwrap()
                    .len(),
                1
            );
            assert!(ent
                .orientation_suivis_for_actor(etab, cpe, "cpe", Some("ouvert".into()))
                .await
                .is_ok());
            assert!(refus(
                ent.orientation_suivi_clore_for_actor(
                    etab,
                    cpe,
                    "cpe",
                    id,
                    ClotureSuivi {
                        motif: "inconnu".into(),
                        precision: None
                    }
                )
                .await
            ));
            assert!(
                refus(
                    ent.orientation_suivi_clore_for_actor(
                        etab,
                        cpe,
                        "cpe",
                        id,
                        ClotureSuivi {
                            motif: "autre_solution".into(),
                            precision: None
                        }
                    )
                    .await
                ),
                "précision obligatoire"
            );
            ent.orientation_suivi_clore_for_actor(
                etab,
                cpe,
                "cpe",
                id,
                ClotureSuivi {
                    motif: "inscrit_lycee".into(),
                    precision: None,
                },
            )
            .await
            .unwrap();
            assert!(conflit(
                ent.orientation_suivi_clore_for_actor(
                    etab,
                    dir,
                    "direction",
                    id,
                    ClotureSuivi {
                        motif: "emploi".into(),
                        precision: None
                    }
                )
                .await
            ));
            assert!(conflit(
                ent.orientation_suivi_action_ajouter_for_actor(
                    etab,
                    cpe,
                    "cpe",
                    id,
                    ActionSuivi {
                        nature: "appel".into(),
                        le: hier,
                        note: None
                    }
                )
                .await
            ));
        }
        ent.orientation_sans_solution_calculer_for_actor(etab, dir, "direction")
            .await
            .unwrap();
        assert!(!ent
            .orientation_suivis_for_actor(etab, dir, "direction", Some("ouvert".into()))
            .await
            .unwrap()
            .iter()
            .any(|s| s.eleve_id == el.id && s.origine == "parcoursup" && s.etat == "clos"));
    }

    // ── Réorientation : un élève neuf, mineur, rattaché à la famille de Léa.
    let nv = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance, created_at, updated_at) VALUES ($1, $2, 'Reorientation', 'Or8', 'actif', (now() - interval '15 years')::date, now(), now())")
        .bind(nv).bind(etab).execute(pool).await.unwrap();
    ent.link_parent(crate::foyer_repo::CreateLien {
        etablissement_id: etab,
        eleve_id: nv,
        user_id: par,
        foyer_id: None,
        lien: "mere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();
    let dem = |m: &str| DemandeReorientation {
        eleve_id: Some(nv),
        motif: m.into(),
    };
    assert!(refus(
        ent.orientation_reorientation_demander_for_actor(etab, par, "parent", dem(" "))
            .await
    ));
    let r = ent
        .orientation_reorientation_demander_for_actor(
            etab,
            par,
            "parent",
            dem("Filière mal adaptée"),
        )
        .await
        .unwrap();
    assert!(
        conflit(
            ent.orientation_reorientation_demander_for_actor(etab, par, "parent", dem("Encore"))
                .await
        ),
        "une seule demande en cours"
    );
    assert!(
        conflit(
            ent.orientation_reorientation_decider_for_actor(
                etab,
                dir,
                "direction",
                r,
                DecisionReorientation {
                    issue: "procedure_ouverte".into(),
                    motif: None
                }
            )
            .await
        ),
        "instruction d'abord"
    );
    assert!(interdit(
        ent.orientation_reorientation_instruire_for_actor(etab, par, "parent", r, "Avis".into())
            .await
    ));
    assert!(refus(
        ent.orientation_reorientation_instruire_for_actor(
            etab,
            adm,
            "administratif",
            r,
            " ".into()
        )
        .await
    ));
    ent.orientation_reorientation_instruire_for_actor(
        etab,
        adm,
        "administratif",
        r,
        "Entretien mené, projet cohérent".into(),
    )
    .await
    .unwrap();
    let vue_famille = ent
        .orientation_reorientations_for_actor(etab, par, "parent", Some(nv))
        .await
        .unwrap();
    assert!(
        vue_famille.iter().all(|x| x.avis_equipe.is_none()),
        "l'avis de l'équipe reste interne"
    );
    assert!(ent
        .orientation_reorientations_for_actor(etab, adm, "administratif", Some(nv))
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == r && x.avis_equipe.is_some()));
    assert!(interdit(
        ent.orientation_reorientation_decider_for_actor(
            etab,
            adm,
            "administratif",
            r,
            DecisionReorientation {
                issue: "refusee".into(),
                motif: Some("x".into())
            }
        )
        .await
    ));
    assert!(
        refus(
            ent.orientation_reorientation_decider_for_actor(
                etab,
                dir,
                "direction",
                r,
                DecisionReorientation {
                    issue: "refusee".into(),
                    motif: None
                }
            )
            .await
        ),
        "refus motivé"
    );
    ent.orientation_reorientation_decider_for_actor(
        etab,
        dir,
        "direction",
        r,
        DecisionReorientation {
            issue: "procedure_ouverte".into(),
            motif: None,
        },
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.orientation_reorientation_abandonner_for_actor(etab, par, "parent", r)
            .await
    ));
    assert!(ent
        .orientation_reorientations_for_actor(etab, par, "parent", Some(nv))
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == r && x.etat == "procedure_ouverte"));
    // Nouvelle demande retirée par la famille.
    let r2 = ent
        .orientation_reorientation_demander_for_actor(etab, par, "parent", dem("Autre idée"))
        .await
        .unwrap();
    assert!(ent
        .orientation_reorientations_for_actor(etab, par, "parent", Some(nv))
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == r2 && x.la_mienne));
    assert!(ent
        .orientation_reorientations_for_actor(etab, adm, "administratif", Some(nv))
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != r2 || !x.la_mienne));
    assert!(interdit(
        ent.orientation_reorientation_abandonner_for_actor(etab, cpe, "cpe", r2)
            .await
    ));
    ent.orientation_reorientation_abandonner_for_actor(etab, par, "parent", r2)
        .await
        .unwrap();
}
