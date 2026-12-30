//! Socle 37 orientation, lot OR3 : entretiens et rencontres obligatoires, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::orientation_or3::{
    Cloture, CompteRendu, DemandeEntretien, OuvertureRencontres, PlanEntretien, Proposition,
    ReponseFamille,
};
use crate::service::{EntDbError, RefusMetier};
use chrono::{Duration, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

#[tokio::test]
async fn or3_entretiens_rencontres() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, par, prof) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.prof.user_id,
    );
    let (lea, tom, parent_tom) = (
        cast.eleve_lea_id,
        cast.eleve_tom_id,
        cast.parent_tom.user_id,
    );
    let pool = ent.pool_verif();
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();

    // ── Entretien : demande de la famille, planification, compte rendu, suites publiées.
    assert!(refus(
        ent.orientation_entretien_demander_for_actor(
            etab,
            par,
            "parent",
            DemandeEntretien {
                eleve_id: lea,
                motif: " ".into()
            }
        )
        .await
    ));
    assert!(
        interdit(
            ent.orientation_entretien_demander_for_actor(
                etab,
                cpe,
                "cpe",
                DemandeEntretien {
                    eleve_id: lea,
                    motif: "x".into()
                }
            )
            .await
        ),
        "vie scolaire : ni gestion ni PP"
    );
    assert!(
        ent.orientation_entretien_demander_for_actor(
            etab,
            par,
            "parent",
            DemandeEntretien {
                eleve_id: tom,
                motif: "Autre enfant".into()
            }
        )
        .await
        .is_err(),
        "pas son enfant"
    );
    let e = ent
        .orientation_entretien_demander_for_actor(
            etab,
            par,
            "parent",
            DemandeEntretien {
                eleve_id: lea,
                motif: "Hésitation entre voie générale et professionnelle".into(),
            },
        )
        .await
        .unwrap();
    assert!(conflit(
        ent.orientation_entretien_demander_for_actor(
            etab,
            par,
            "parent",
            DemandeEntretien {
                eleve_id: lea,
                motif: "Doublon".into()
            }
        )
        .await
    ));
    assert!(ent
        .orientation_entretiens_a_traiter_for_actor(etab, adm, "administratif")
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == e && x.demande_origine == "famille"));
    assert!(interdit(
        ent.orientation_entretiens_a_traiter_for_actor(etab, par, "parent")
            .await
    ));
    assert!(
        conflit(
            ent.orientation_entretien_tenir_for_actor(
                etab,
                adm,
                "administratif",
                e,
                CompteRendu {
                    points_abordes: "x".into(),
                    suites_convenues: None
                }
            )
            .await
        ),
        "pas encore planifié"
    );
    let plan = |u| PlanEntretien {
        responsable_user_id: u,
        prevu_le: Utc::now() + Duration::days(7),
        lieu: Some("Bureau du PP".into()),
    };
    assert!(
        ent.orientation_entretien_planifier_for_actor(
            etab,
            adm,
            "administratif",
            e,
            plan(Uuid::new_v4())
        )
        .await
        .is_err(),
        "responsable inconnu"
    );
    assert!(interdit(
        ent.orientation_entretien_planifier_for_actor(etab, par, "parent", e, plan(prof))
            .await
    ));
    ent.orientation_entretien_planifier_for_actor(etab, adm, "administratif", e, plan(prof))
        .await
        .unwrap();
    // Seul le responsable désigné ou un gestionnaire tient l'entretien.
    assert!(interdit(
        ent.orientation_entretien_tenir_for_actor(
            etab,
            cpe,
            "cpe",
            e,
            CompteRendu {
                points_abordes: "x".into(),
                suites_convenues: None
            }
        )
        .await
    ));
    assert!(refus(
        ent.orientation_entretien_tenir_for_actor(
            etab,
            adm,
            "administratif",
            e,
            CompteRendu {
                points_abordes: " ".into(),
                suites_convenues: None
            }
        )
        .await
    ));
    ent.orientation_entretien_tenir_for_actor(
        etab,
        adm,
        "administratif",
        e,
        CompteRendu {
            points_abordes: "Goûts, résultats, portes ouvertes".into(),
            suites_convenues: Some("Visiter deux lycées avant mars".into()),
        },
    )
    .await
    .unwrap();
    assert!(
        conflit(
            ent.orientation_entretien_annuler_for_actor(etab, adm, "administratif", e)
                .await
        ),
        "tenu : plus d'annulation"
    );
    // La famille ne voit ni les points abordés ni les suites tant qu'elles ne sont pas publiées (R-OR20).
    let vf = ent
        .orientation_entretiens_eleve_for_actor(etab, par, "parent", lea)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == e)
        .unwrap();
    assert!(vf.points_abordes.is_none() && vf.suites_convenues.is_none() && !vf.suites_publiees);
    let vp = ent
        .orientation_entretiens_eleve_for_actor(etab, adm, "administratif", lea)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == e)
        .unwrap();
    assert!(vp.points_abordes.is_some() && vp.suites_convenues.is_some());
    assert!(interdit(
        ent.orientation_entretien_publier_suites_for_actor(etab, par, "parent", e)
            .await
    ));
    ent.orientation_entretien_publier_suites_for_actor(etab, adm, "administratif", e)
        .await
        .unwrap();
    let vf = ent
        .orientation_entretiens_eleve_for_actor(etab, par, "parent", lea)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == e)
        .unwrap();
    assert!(
        vf.points_abordes.is_none()
            && vf.suites_convenues.as_deref() == Some("Visiter deux lycées avant mars")
    );
    assert!(
        ent.orientation_entretiens_eleve_for_actor(etab, par, "parent", tom)
            .await
            .is_err(),
        "la famille ne lit que ses enfants"
    );
    assert!(interdit(
        ent.orientation_entretiens_eleve_for_actor(etab, cpe, "cpe", lea)
            .await
    ));
    // Gardes SQL : entretien tenu figé, aucune suppression.
    assert!(sqlx::query("UPDATE ent_ori_entretien SET points_abordes = 'autre' WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(e).execute(pool).await.is_err());
    assert!(sqlx::query("UPDATE ent_ori_entretien SET suites_publiees = false WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(e).execute(pool).await.is_err());
    assert!(
        sqlx::query("DELETE FROM ent_ori_entretien WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(e)
            .execute(pool)
            .await
            .is_err()
    );
    // Une demande de la famille s'annule par la famille.
    let e2 = ent
        .orientation_entretien_demander_for_actor(
            etab,
            par,
            "parent",
            DemandeEntretien {
                eleve_id: lea,
                motif: "Seconde demande".into(),
            },
        )
        .await
        .unwrap();
    assert!(
        interdit(
            ent.orientation_entretien_annuler_for_actor(etab, parent_tom, "parent", e2)
                .await
        ) || ent
            .orientation_entretien_annuler_for_actor(etab, parent_tom, "parent", e2)
            .await
            .is_err()
    );
    ent.orientation_entretien_annuler_for_actor(etab, par, "parent", e2)
        .await
        .unwrap();
    assert!(conflit(
        ent.orientation_entretien_annuler_for_actor(etab, adm, "administratif", e2)
            .await
    ));

    // ── Rencontres obligatoires : campagne par niveau, proposition, réponse de la famille, clôture.
    let niveau = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Troisième test OR3')").bind(niveau).bind(etab).bind(format!("r_{}", &niveau.simple().to_string()[..8])).execute(pool).await.unwrap();
    // Un élève neuf, rattaché à la famille de Léa, pour ne toucher à aucune affectation du labo.
    let nv = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1, $2, 'Rencontre', 'Or3', 'actif', now(), now())").bind(nv).bind(etab).execute(pool).await.unwrap();
    ent.link_parent(crate::foyer_repo::CreateLien {
        etablissement_id: etab,
        eleve_id: nv,
        user_id: par,
        foyer_id: None,
        lien: "pere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();
    let classe = Uuid::new_v4();
    let annee: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, niveau_id, code, libelle) VALUES ($1, $2, $3, $4, 'T3OR3', 'T3-OR3')").bind(classe).bind(etab).bind(annee).bind(niveau).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) VALUES ($1, $2, $3, $4, $5, (now() - interval '30 days')::date)")
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(nv).bind(classe).execute(pool).await.unwrap();
    let (d0, d1) = (
        NaiveDate::from_ymd_opt(2027, 1, 11).unwrap(),
        NaiveDate::from_ymd_opt(2027, 3, 12).unwrap(),
    );
    let ouv = |d0, d1| OuvertureRencontres {
        annee_id: None,
        niveau_id: niveau,
        periode_debut: d0,
        periode_fin: d1,
    };
    assert!(interdit(
        ent.orientation_rencontres_ouvrir_for_actor(etab, par, "parent", ouv(d0, d1))
            .await
    ));
    assert!(refus(
        ent.orientation_rencontres_ouvrir_for_actor(etab, adm, "administratif", ouv(d1, d0))
            .await
    ));
    let camp = ent
        .orientation_rencontres_ouvrir_for_actor(etab, adm, "administratif", ouv(d0, d1))
        .await
        .unwrap();
    assert!(
        conflit(
            ent.orientation_rencontres_ouvrir_for_actor(etab, adm, "administratif", ouv(d0, d1))
                .await
        ),
        "une campagne par niveau"
    );
    assert_eq!(
        ent.orientation_rencontres_completer_for_actor(etab, adm, "administratif", camp)
            .await
            .unwrap(),
        0,
        "rejouable"
    );
    let c = ent
        .orientation_rencontres_campagnes_for_actor(etab, dir, "direction", None)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == camp)
        .unwrap();
    assert_eq!((c.attendues, c.faites), (1, 0));
    let tab = ent
        .orientation_rencontres_tableau_for_actor(etab, adm, "administratif", camp)
        .await
        .unwrap();
    assert_eq!(tab.len(), 1);
    let r = tab[0].id;
    assert_eq!(
        (
            tab[0].eleve_id,
            tab[0].etat.as_str(),
            tab[0].classe.as_deref()
        ),
        (nv, "attendue", Some("T3-OR3"))
    );
    assert!(interdit(
        ent.orientation_rencontres_tableau_for_actor(etab, cpe, "cpe", camp)
            .await
    ));
    assert!(
        conflit(
            ent.orientation_rencontre_repondre_for_actor(
                etab,
                par,
                "parent",
                r,
                ReponseFamille {
                    accepte: true,
                    motif: None
                }
            )
            .await
        ),
        "rien de proposé"
    );
    let prop = Proposition {
        prevue_le: Utc::now() + Duration::days(10),
    };
    assert!(interdit(
        ent.orientation_rencontre_proposer_for_actor(etab, par, "parent", r, prop.clone())
            .await
    ));
    ent.orientation_rencontre_proposer_for_actor(etab, adm, "administratif", r, prop.clone())
        .await
        .unwrap();
    assert!(
        refus(
            ent.orientation_rencontre_repondre_for_actor(
                etab,
                par,
                "parent",
                r,
                ReponseFamille {
                    accepte: false,
                    motif: None
                }
            )
            .await
        ),
        "un refus porte un motif"
    );
    assert!(
        interdit(
            ent.orientation_rencontre_repondre_for_actor(
                etab,
                adm,
                "administratif",
                r,
                ReponseFamille {
                    accepte: true,
                    motif: None
                }
            )
            .await
        ),
        "la réponse est celle de la famille"
    );
    assert!(ent
        .orientation_rencontre_repondre_for_actor(
            etab,
            parent_tom,
            "parent",
            r,
            ReponseFamille {
                accepte: true,
                motif: None
            }
        )
        .await
        .is_err());
    ent.orientation_rencontre_repondre_for_actor(
        etab,
        par,
        "parent",
        r,
        ReponseFamille {
            accepte: true,
            motif: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.orientation_rencontres_eleve_for_actor(etab, par, "parent", nv)
            .await
            .unwrap()
            .iter()
            .find(|x| x.id == r)
            .unwrap()
            .etat,
        "confirmee"
    );
    let clo = |issue: &str, faite_le, motif: Option<&str>| Cloture {
        issue: issue.into(),
        faite_le,
        motif: motif.map(Into::into),
    };
    assert!(refus(
        ent.orientation_rencontre_clore_for_actor(
            etab,
            adm,
            "administratif",
            r,
            clo("faite", None, None)
        )
        .await
    ));
    assert!(refus(
        ent.orientation_rencontre_clore_for_actor(
            etab,
            adm,
            "administratif",
            r,
            clo("impossible", None, None)
        )
        .await
    ));
    assert!(refus(
        ent.orientation_rencontre_clore_for_actor(
            etab,
            adm,
            "administratif",
            r,
            clo("autre", None, Some("x"))
        )
        .await
    ));
    assert!(interdit(
        ent.orientation_rencontre_clore_for_actor(
            etab,
            par,
            "parent",
            r,
            clo("faite", Some(d0), None)
        )
        .await
    ));
    ent.orientation_rencontre_clore_for_actor(
        etab,
        adm,
        "administratif",
        r,
        clo("faite", Some(d0), None),
    )
    .await
    .unwrap();
    assert!(
        conflit(
            ent.orientation_rencontre_clore_for_actor(
                etab,
                adm,
                "administratif",
                r,
                clo("impossible", None, Some("tardif"))
            )
            .await
        ),
        "rencontre close"
    );
    assert!(conflit(
        ent.orientation_rencontre_proposer_for_actor(etab, adm, "administratif", r, prop)
            .await
    ));
    let c = ent
        .orientation_rencontres_campagnes_for_actor(etab, dir, "direction", None)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == camp)
        .unwrap();
    assert_eq!((c.attendues, c.faites), (0, 1));
    assert!(
        sqlx::query("DELETE FROM ent_ori_rencontre WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(r)
            .execute(pool)
            .await
            .is_err()
    );
}
