//! Socle 25, lots P6b (plans d'apurement) et P6c (dossiers, tableau des impayés) : migration 5511.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::finances::aujourd_hui;
use crate::paiements_plans::*;
use crate::tests_paiements_p3::{compta, direction, famille, labo, PARENT};
use chrono::Duration;
use ent_auth::Action;
use ent_types::finances::ReglementBody;
use ent_types::paiements_plans::*;
use uuid::Uuid;

fn proposer(foyer: Uuid, nb: i32) -> ProposerPlanBody {
    ProposerPlanBody {
        foyer_id: foyer,
        nb_echeances: nb,
        premiere_echeance: aujourd_hui() + Duration::days(30),
    }
}

fn motif(m: &str) -> MotifBody {
    MotifBody { motif: m.into() }
}

async fn n3_autre_que(ent: &PgEnt, c: &LaboCast, exclu: Uuid) -> Option<(Uuid, &'static str)> {
    for p in [direction(c), compta(c)] {
        if p.0 != exclu
            && ent
                .a_action_etablissement(c.etablissement_id, p.0, p.1, Action::FacturationExporter)
                .await
                .unwrap()
        {
            return Some(p);
        }
    }
    None
}

#[tokio::test]
async fn plan_signe_par_le_payeur_suspend_les_relances_et_ne_change_plus() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let en_retard = aujourd_hui() - Duration::days(40);
    let f = famille(&ent, &c, lea, &[(1, 30_000, en_retard)]).await;

    // Refus : famille et professeur ne proposent rien ; 1 mensualité ; foyer qui ne doit rien.
    assert!(matches!(
        ent.proposer_plan_for_actor(etab, lea, PARENT, &proposer(f.foyer, 3))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.proposer_plan_for_actor(etab, gu, gr, &proposer(f.foyer, 1))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let mut passe = proposer(f.foyer, 3);
    passe.premiere_echeance = aujourd_hui() - Duration::days(1);
    assert!(matches!(
        ent.proposer_plan_for_actor(etab, gu, gr, &passe).await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    let plan = ent
        .proposer_plan_for_actor(etab, gu, gr, &proposer(f.foyer, 3))
        .await
        .unwrap();
    assert_eq!(plan.statut, "propose");
    assert_eq!(plan.total_centimes, 30_000);
    assert_eq!(
        plan.echeances
            .iter()
            .map(|e| e.montant_centimes)
            .sum::<i64>(),
        30_000
    );
    // Un seul plan vivant par foyer.
    assert!(matches!(
        ent.proposer_plan_for_actor(etab, gu, gr, &proposer(f.foyer, 4))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // Signature : mauvaise empreinte refusée, personnel refusé, autre payeur introuvable.
    assert!(matches!(
        ent.signer_plan_famille(
            etab,
            lea,
            PARENT,
            plan.id,
            &SignerPlanBody {
                texte_sha256: "0".repeat(64)
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.signer_plan_famille(
            etab,
            gu,
            gr,
            plan.id,
            &SignerPlanBody {
                texte_sha256: plan.texte_sha256.clone()
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .signer_plan_famille(
            etab,
            c.parent_tom.user_id,
            PARENT,
            plan.id,
            &SignerPlanBody {
                texte_sha256: plan.texte_sha256.clone()
            }
        )
        .await
        .is_err());
    // Une relance est due avant la signature.
    let rap = ent.proposer_relances_for_actor(etab, gu, gr).await.unwrap();
    assert!(rap.proposees.iter().any(|r| r.foyer_id == f.foyer));
    let relance = rap
        .proposees
        .iter()
        .find(|r| r.foyer_id == f.foyer)
        .unwrap()
        .id;

    let signe = ent
        .signer_plan_famille(
            etab,
            lea,
            PARENT,
            plan.id,
            &SignerPlanBody {
                texte_sha256: plan.texte_sha256.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(signe.statut, "actif");
    assert!(signe.signe_le.is_some());
    // Le plan signé ouvre la situation « plan » : la relance déjà proposée ne part plus.
    let sit = ent
        .situations_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap();
    assert!(sit.iter().any(|s| s.code == "plan" && s.suspend_relances));
    assert!(matches!(
        ent.decider_relance_for_actor(etab, gu, gr, relance, true)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Le plan ne se modifie pas, ne se supprime pas ; la signature non plus.
    assert!(
        sqlx::query("UPDATE ent_pay_plan SET texte = 'autre' WHERE id = $1")
            .bind(plan.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_pay_plan SET signe_le = now() - interval '1 day' WHERE id = $1"
    )
    .bind(plan.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(sqlx::query("DELETE FROM ent_pay_plan WHERE id = $1")
        .bind(plan.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // La famille voit son plan ; pas celui d'un autre.
    assert_eq!(
        ent.plans_famille_for_actor(etab, lea, PARENT)
            .await
            .unwrap()
            .iter()
            .filter(|p| p.id == plan.id)
            .count(),
        1
    );
    assert!(!ent
        .plans_famille_for_actor(etab, c.parent_tom.user_id, PARENT)
        .await
        .unwrap()
        .iter()
        .any(|p| p.id == plan.id));
}

#[tokio::test]
async fn deux_echeances_manquees_proposent_la_revocation_sans_la_prononcer() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let f = famille(
        &ent,
        &c,
        lea,
        &[(1, 30_000, aujourd_hui() - Duration::days(40))],
    )
    .await;
    let plan = ent
        .proposer_plan_for_actor(etab, gu, gr, &proposer(f.foyer, 3))
        .await
        .unwrap();
    ent.signer_plan_famille(
        etab,
        lea,
        PARENT,
        plan.id,
        &SignerPlanBody {
            texte_sha256: plan.texte_sha256.clone(),
        },
    )
    .await
    .unwrap();
    let premiere = plan.echeances[0].date_echeance;

    // Avant la première échéance : rien. Une échéance manquée : pas de révocation proposée.
    let r0 = ent
        .evaluer_plans(etab, gu, gr, premiere - Duration::days(1))
        .await
        .unwrap();
    assert!(r0.echeances_manquees.is_empty() && r0.revocations_proposees.is_empty());
    let r1 = ent
        .evaluer_plans(etab, gu, gr, premiere + Duration::days(GRACE_JOURS + 1))
        .await
        .unwrap();
    assert_eq!(r1.echeances_manquees.len(), 1);
    assert!(r1.revocations_proposees.is_empty());
    // Deux manquées : la révocation est **proposée**, le plan reste en vie et la situation aussi.
    let r2 = ent
        .evaluer_plans(
            etab,
            gu,
            gr,
            plan.echeances[1].date_echeance + Duration::days(GRACE_JOURS + 1),
        )
        .await
        .unwrap();
    assert_eq!(r2.revocations_proposees, vec![plan.id]);
    let p = &ent
        .plans_for_actor(etab, gu, gr, Some(f.foyer))
        .await
        .unwrap()[0];
    assert_eq!(p.statut, "revocation_proposee");
    assert!(ent
        .situations_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap()
        .iter()
        .any(|s| s.code == "plan"));
    // Une nouvelle évaluation ne révoque pas seule.
    ent.evaluer_plans(
        etab,
        gu,
        gr,
        plan.echeances[2].date_echeance + Duration::days(30),
    )
    .await
    .unwrap();
    assert_ne!(
        ent.plans_for_actor(etab, gu, gr, Some(f.foyer))
            .await
            .unwrap()[0]
            .statut,
        "revoque"
    );

    // La révocation est une décision N3 avec un motif ; le maintien aussi.
    let Some((vu, vr)) = n3_autre_que(&ent, &c, Uuid::nil()).await else {
        panic!("aucun détenteur du N3 dans le labo")
    };
    if !ent
        .a_action_etablissement(etab, gu, gr, Action::FacturationExporter)
        .await
        .unwrap()
    {
        assert!(matches!(
            ent.revoquer_plan_for_actor(etab, gu, gr, plan.id, &motif("non"))
                .await,
            Err(EntDbError::Forbidden)
        ));
    }
    assert!(matches!(
        ent.revoquer_plan_for_actor(etab, vu, vr, plan.id, &motif("  "))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let m = ent
        .maintenir_plan_for_actor(etab, vu, vr, plan.id, &motif("La famille a repris contact"))
        .await
        .unwrap();
    assert_eq!(m.statut, "actif");
    // Revoquer un plan actif (sans proposition) est refusé.
    assert!(matches!(
        ent.revoquer_plan_for_actor(etab, vu, vr, plan.id, &motif("trop tôt"))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    ent.evaluer_plans(
        etab,
        gu,
        gr,
        plan.echeances[2].date_echeance + Duration::days(60),
    )
    .await
    .unwrap();
    let r = ent
        .revoquer_plan_for_actor(
            etab,
            vu,
            vr,
            plan.id,
            &motif("Deux échéances non réglées, aucun contact"),
        )
        .await
        .unwrap();
    assert_eq!(r.statut, "revoque");
    // La situation « plan » est close : les relances peuvent reprendre.
    assert!(!ent
        .situations_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap()
        .iter()
        .any(|s| s.code == "plan"));
}

#[tokio::test]
async fn plan_solde_se_termine_et_demande_de_la_famille() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let f = famille(
        &ent,
        &c,
        lea,
        &[(1, 20_000, aujourd_hui() + Duration::days(10))],
    )
    .await;
    // Demande de la famille ; un non-payeur ne demande rien.
    let b = DemanderPlanBody {
        foyer_id: f.foyer,
        nb_echeances: 2,
        premiere_echeance: aujourd_hui() + Duration::days(30),
    };
    assert!(ent
        .demander_plan_famille(etab, c.parent_tom.user_id, PARENT, &b)
        .await
        .is_err());
    let dem = ent
        .demander_plan_famille(etab, lea, PARENT, &b)
        .await
        .unwrap();
    assert_eq!(dem.statut, "demande");
    assert_eq!(dem.origine, "famille");
    // Pas de signature avant que la comptabilité retienne la demande.
    assert!(matches!(
        ent.signer_plan_famille(
            etab,
            lea,
            PARENT,
            dem.id,
            &SignerPlanBody {
                texte_sha256: dem.texte_sha256.clone()
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert_eq!(
        ent.accepter_demande_plan_for_actor(etab, gu, gr, dem.id)
            .await
            .unwrap()
            .statut,
        "propose"
    );
    ent.signer_plan_famille(
        etab,
        lea,
        PARENT,
        dem.id,
        &SignerPlanBody {
            texte_sha256: dem.texte_sha256.clone(),
        },
    )
    .await
    .unwrap();
    // Tout est réglé après la signature : le plan se termine à l'évaluation.
    ent.enregistrer_reglement_for_actor(
        etab,
        gu,
        gr,
        &ReglementBody {
            foyer_id: f.foyer,
            montant_centimes: 20_000,
            moyen: "virement".into(),
            reference: None,
            recu_le: None,
        },
    )
    .await
    .unwrap();
    let r = ent
        .evaluer_plans(etab, gu, gr, aujourd_hui() + Duration::days(200))
        .await
        .unwrap();
    assert_eq!(r.termines, vec![dem.id]);
    assert_eq!(
        ent.plans_for_actor(etab, gu, gr, Some(f.foyer))
            .await
            .unwrap()[0]
            .statut,
        "termine"
    );
    // Un plan terminé ne change plus.
    assert!(
        sqlx::query("UPDATE ent_pay_plan SET statut = 'actif' WHERE id = $1")
            .bind(dem.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

fn dossier(foyer: Uuid, nature: &str) -> PreparerDossierBody {
    PreparerDossierBody {
        foyer_id: foyer,
        nature: nature.into(),
        pieces: Some("Factures, relances".into()),
        note: Some("Contact sans suite".into()),
    }
}

#[tokio::test]
async fn dossier_decide_par_une_autre_personne_jamais_envoye_seul_jamais_pour_un_deuil() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let f = famille(
        &ent,
        &c,
        lea,
        &[(1, 15_000, aujourd_hui() - Duration::days(100))],
    )
    .await;

    // Famille et professeur ne préparent rien ; nature inconnue.
    assert!(matches!(
        ent.preparer_dossier_for_actor(etab, lea, PARENT, &dossier(f.foyer, "mise_en_demeure"))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.preparer_dossier_for_actor(etab, gu, gr, &dossier(f.foyer, "saisie"))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    // R-F20 : une famille en deuil n'a aucun dossier.
    let deuil = ent
        .ouvrir_situation_for_actor(
            etab,
            gu,
            gr,
            &ent_types::paiements_recouvrement::OuvrirSituationBody {
                foyer_id: f.foyer,
                code: "deuil".into(),
                motif: "Décès d'un parent".into(),
                debut: None,
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.preparer_dossier_for_actor(etab, gu, gr, &dossier(f.foyer, "mise_en_demeure"))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    ent.clore_situation_for_actor(
        etab,
        gu,
        gr,
        deuil.id,
        &ent_types::paiements_recouvrement::CloreSituationBody {
            motif: "Fin du suivi".into(),
        },
    )
    .await
    .unwrap();

    let dos = ent
        .preparer_dossier_for_actor(etab, gu, gr, &dossier(f.foyer, "mise_en_demeure"))
        .await
        .unwrap();
    assert_eq!(dos.statut, "prepare");
    assert_eq!(dos.montant_du_centimes, 15_000);
    assert!(
        matches!(
            ent.preparer_dossier_for_actor(etab, gu, gr, &dossier(f.foyer, "mise_en_demeure"))
                .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "un seul dossier ouvert par nature"
    );
    // Jamais d'envoi sans décision.
    let Some((vu, vr)) = n3_autre_que(&ent, &c, gu).await else {
        panic!("aucun autre détenteur du N3 dans le labo")
    };
    assert!(matches!(
        ent.envoyer_dossier_for_actor(
            etab,
            vu,
            vr,
            dos.id,
            &EnvoyerDossierBody {
                mode: "lrar".into(),
                reference: "LRAR 1".into()
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Le préparateur ne décide pas seul.
    if ent
        .a_action_etablissement(etab, gu, gr, Action::FacturationExporter)
        .await
        .unwrap()
    {
        assert!(matches!(
            ent.decider_dossier_for_actor(etab, gu, gr, dos.id, &motif("Décision"))
                .await,
            Err(EntDbError::ConflitDossier(_))
        ));
    }
    assert!(matches!(
        ent.decider_dossier_for_actor(etab, vu, vr, dos.id, &motif(""))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let dec = ent
        .decider_dossier_for_actor(
            etab,
            vu,
            vr,
            dos.id,
            &motif("Famille injoignable depuis trois mois"),
        )
        .await
        .unwrap();
    assert_eq!(dec.statut, "decide");
    // Mode d'envoi cohérent : une mise en demeure ne se dépose pas au greffe.
    assert!(matches!(
        ent.envoyer_dossier_for_actor(
            etab,
            vu,
            vr,
            dos.id,
            &EnvoyerDossierBody {
                mode: "greffe".into(),
                reference: "G1".into()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let env = ent
        .envoyer_dossier_for_actor(
            etab,
            vu,
            vr,
            dos.id,
            &EnvoyerDossierBody {
                mode: "lrar".into(),
                reference: "LRAR 1A234".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(env.statut, "envoye");
    assert_eq!(env.reference_envoi.as_deref(), Some("LRAR 1A234"));
    // La décision et le dossier ne se rouvrent pas.
    assert!(
        sqlx::query("UPDATE ent_pay_dossier SET decide_par = $2 WHERE id = $1")
            .bind(dos.id)
            .bind(gu)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_pay_dossier WHERE id = $1")
        .bind(dos.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // Injonction : dépôt au greffe, constaté par une personne.
    let inj = ent
        .preparer_dossier_for_actor(etab, gu, gr, &dossier(f.foyer, "injonction"))
        .await
        .unwrap();
    ent.decider_dossier_for_actor(
        etab,
        vu,
        vr,
        inj.id,
        &motif("Mise en demeure restée sans réponse"),
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.envoyer_dossier_for_actor(
            etab,
            vu,
            vr,
            inj.id,
            &EnvoyerDossierBody {
                mode: "lrar".into(),
                reference: "X".into()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert_eq!(
        ent.envoyer_dossier_for_actor(
            etab,
            vu,
            vr,
            inj.id,
            &EnvoyerDossierBody {
                mode: "greffe".into(),
                reference: "RG 27/00123".into()
            }
        )
        .await
        .unwrap()
        .statut,
        "depose"
    );
    // Un foyer avec un plan vivant n'a pas de nouveau dossier : on clôt, puis on propose un plan.
    ent.clore_dossier_for_actor(
        etab,
        gu,
        gr,
        dos.id,
        &CloreDossierBody {
            issue: "plan".into(),
        },
    )
    .await
    .unwrap();
    ent.clore_dossier_for_actor(
        etab,
        gu,
        gr,
        inj.id,
        &CloreDossierBody {
            issue: "abandonne".into(),
        },
    )
    .await
    .unwrap();
    let plan = ent
        .proposer_plan_for_actor(etab, gu, gr, &proposer(f.foyer, 3))
        .await
        .unwrap();
    ent.signer_plan_famille(
        etab,
        lea,
        PARENT,
        plan.id,
        &SignerPlanBody {
            texte_sha256: plan.texte_sha256.clone(),
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.preparer_dossier_for_actor(etab, gu, gr, &dossier(f.foyer, "mediation"))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

#[tokio::test]
async fn purge_apres_regularisation_et_tableau_des_impayes_masque_les_petites_tranches() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let f = famille(
        &ent,
        &c,
        lea,
        &[(1, 8_000, aujourd_hui() - Duration::days(120))],
    )
    .await;
    let dos = ent
        .preparer_dossier_for_actor(etab, gu, gr, &dossier(f.foyer, "mediation"))
        .await
        .unwrap();

    // Tableau : ce foyer est seul dans sa tranche, donc masquée ; jamais de nom.
    let t = ent.tableau_impayes_for_actor(etab, gu, gr).await.unwrap();
    assert_eq!(t.seuil_diffusion, SEUIL_DIFFUSION);
    for tr in &t.tranches {
        assert_eq!(
            tr.masquee,
            tr.nb_foyers.is_none() && tr.total_centimes.is_none()
        );
        if let Some(n) = tr.nb_foyers {
            assert!(n == 0 || n >= SEUIL_DIFFUSION, "{tr:?}");
        }
    }
    assert!(matches!(
        ent.tableau_impayes_for_actor(etab, lea, PARENT).await,
        Err(EntDbError::Forbidden)
    ));

    // Régularisation : le foyer paie, le dossier se clôt ; rien n'est effacé avant le délai.
    ent.enregistrer_reglement_for_actor(
        etab,
        gu,
        gr,
        &ReglementBody {
            foyer_id: f.foyer,
            montant_centimes: 8_000,
            moyen: "virement".into(),
            reference: None,
            recu_le: None,
        },
    )
    .await
    .unwrap();
    ent.clore_dossier_for_actor(
        etab,
        gu,
        gr,
        dos.id,
        &CloreDossierBody {
            issue: "regularise".into(),
        },
    )
    .await
    .unwrap();
    assert!(!ent
        .purger_dossiers(etab, gu, gr, aujourd_hui())
        .await
        .unwrap()
        .purges
        .contains(&dos.id));
    assert!(ent
        .dossiers_for_actor(etab, gu, gr, Some(f.foyer))
        .await
        .unwrap()[0]
        .pieces
        .is_some());
    // Après le délai : textes effacés, l'historique du dossier reste.
    let apres = aujourd_hui() + Duration::days(DELAI_PURGE_JOURS + 1);
    assert!(ent
        .purger_dossiers(etab, gu, gr, apres)
        .await
        .unwrap()
        .purges
        .contains(&dos.id));
    let l = &ent
        .dossiers_for_actor(etab, gu, gr, Some(f.foyer))
        .await
        .unwrap()[0];
    assert!(l.purge && l.pieces.is_none() && l.note.is_none());
    assert_eq!(l.issue.as_deref(), Some("regularise"));
    assert!(
        ent.purger_dossiers(etab, gu, gr, apres)
            .await
            .unwrap()
            .purges
            .is_empty(),
        "une seule fois"
    );
}
