//! Socle 49 (paie), lots RH4b et RH4c : décisions, variables posées, contestation, contrôles, arrêté (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | prime = décision de la direction, une variable par décision, retenue motivée, jamais pour soi-même | `decisions_et_variables_posees` |
//! | contestation par le salarié, réponse de la gestion, variable d'autrui introuvable | `contestation_du_salarie` |
//! | anomalie bloquante : motivée avant l'arrêté ; arrêté idempotent, jamais pour sa propre paie ; période figée ; réouverture | `controles_arret_reouverture` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

async fn droits(ent: &PgEnt, c: &Cadre) {
    donner(
        ent,
        c.etab,
        c.gest,
        &["rh.temps.gerer", "paie.variables.gerer"],
    )
    .await;
    donner(
        ent,
        c.etab,
        c.valid,
        &["rh.temps.valider", "paie.arreter", "paie.variables.decider"],
    )
    .await;
}

async fn periode_decembre(ent: &PgEnt, c: &Cadre) -> PeriodeDto {
    ent.rh_ouvrir_periode_a(
        c.etab,
        c.gest,
        SEC,
        &OuvrirPeriodeBody {
            employeur_id: c.employeur,
            mois: jour(12, 1),
        },
        t(7, 9),
    )
    .await
    .unwrap()
}

fn decision(salarie: Uuid, nature: &str, montant: i64) -> PrendreDecisionBody {
    PrendreDecisionBody {
        salarie_id: salarie,
        nature: nature.into(),
        montant_centimes: montant,
        motif: "implication exceptionnelle".into(),
    }
}

fn pose(
    salarie: Uuid,
    rubrique: &str,
    montant: Option<i64>,
    decision: Option<Uuid>,
    motif: Option<&str>,
) -> PoserVariableBody {
    PoserVariableBody {
        salarie_id: salarie,
        rubrique: rubrique.into(),
        montant_centimes: montant,
        decision_id: decision,
        motif: motif.map(Into::into),
    }
}

#[tokio::test]
async fn decisions_et_variables_posees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits(&ent, &c).await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
    let p = periode_decembre(&ent, &c).await;
    // La décision relève de la direction, pas de la gestion ; montants et motif bornés.
    interdit(
        ent.rh_prendre_decision_a(
            c.etab,
            c.gest,
            SEC,
            &decision(s.id, "prime", 50_000),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_prendre_decision_a(
            c.etab,
            c.valid,
            COMPTA,
            &decision(s.id, "bonus", 50_000),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_prendre_decision_a(
            c.etab,
            c.valid,
            COMPTA,
            &decision(s.id, "prime", 0),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_prendre_decision_a(
            c.etab,
            c.valid,
            COMPTA,
            &PrendreDecisionBody {
                motif: " ".into(),
                ..decision(s.id, "prime", 100)
            },
            t(7, 9),
        )
        .await,
    );
    let d = ent
        .rh_prendre_decision_a(
            c.etab,
            c.valid,
            COMPTA,
            &decision(s.id, "prime", 50_000),
            t(7, 9),
        )
        .await
        .unwrap();
    // Jamais pour soi-même : la direction qui est elle-même salariée ne se décide pas de prime.
    donner(&ent, c.etab, cast.prof.user_id, &["paie.variables.decider"]).await;
    interdit(
        ent.rh_prendre_decision_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            &decision(s.id, "prime", 100),
            t(7, 9),
        )
        .await,
    );
    // R-RH41 : le salarié gestionnaire ne pose, n'annule ni ne valide ses propres variables.
    donner(&ent, c.etab, cast.prof.user_id, &["paie.variables.gerer"]).await;
    interdit(
        ent.rh_poser_variable_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            p.id,
            &pose(s.id, "retenue", Some(100), None, Some("motif")),
            t(7, 10),
        )
        .await,
    );
    let mienne = ent
        .rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(
                s.id,
                "indemnite_transport",
                Some(100),
                None,
                Some("forfait"),
            ),
            t(7, 10),
        )
        .await
        .unwrap();
    interdit(
        ent.rh_annuler_variable_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            mienne.id,
            "je la retire",
            t(7, 10),
        )
        .await,
    );
    interdit(
        ent.rh_valider_variables_a(c.etab, cast.prof.user_id, "enseignant", p.id, t(7, 10))
            .await,
    );
    ent.rh_annuler_variable_a(c.etab, c.gest, SEC, mienne.id, "saisie d'essai", t(7, 10))
        .await
        .unwrap();
    // R-RH62 : habilitée à poser des variables, une personne n'en pose pas sur sa propre paie, même décidées par une autre.
    donner(&ent, c.etab, cast.prof.user_id, &["paie.variables.gerer"]).await;
    for corps in [
        pose(s.id, "prime", None, Some(d.id), None),
        pose(
            s.id,
            "indemnite_transport",
            Some(5_000),
            None,
            Some("abonnement"),
        ),
    ] {
        interdit(
            ent.rh_poser_variable_a(
                c.etab,
                cast.prof.user_id,
                "enseignant",
                p.id,
                &corps,
                t(7, 10),
            )
            .await,
        );
    }
    // Une prime sans décision, ou avec la décision d'un autre, est refusée.
    invalide(
        ent.rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(s.id, "prime", Some(50_000), None, None),
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(s.id, "indemnite", None, Some(d.id), None),
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(s.id, "prime", None, Some(Uuid::new_v4()), None),
            t(7, 10),
        )
        .await,
    );
    interdit(
        ent.rh_poser_variable_a(
            c.etab,
            c.valid,
            COMPTA,
            p.id,
            &pose(s.id, "prime", None, Some(d.id), None),
            t(7, 10),
        )
        .await,
    );
    let v = ent
        .rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(s.id, "prime", None, Some(d.id), None),
            t(7, 10),
        )
        .await
        .unwrap();
    assert_eq!((v.quantite, v.unite.as_str()), (50_000, "centimes"));
    // Une décision ne finance qu'une variable vivante.
    en_conflit(
        ent.rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(s.id, "prime", None, Some(d.id), None),
            t(7, 11),
        )
        .await,
    );
    // Retenue : motivée, montant positif saisi, stockée en négatif ; sans motif ou avec décision : refus.
    invalide(
        ent.rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(s.id, "retenue", Some(2_000), None, None),
            t(7, 11),
        )
        .await,
    );
    invalide(
        ent.rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(s.id, "retenue", Some(0), None, Some("avance du 3")),
            t(7, 11),
        )
        .await,
    );
    invalide(
        ent.rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(s.id, "inconnue", Some(1), None, Some("motif")),
            t(7, 11),
        )
        .await,
    );
    let r = ent
        .rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(
                s.id,
                "retenue",
                Some(2_000),
                None,
                Some("avance du 3 décembre"),
            ),
            t(7, 11),
        )
        .await
        .unwrap();
    assert_eq!(r.quantite, -2_000);
    // Salarié d'un autre employeur : refus. Période inconnue : introuvable.
    assert!(ent
        .rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &pose(s.id, "retenue", Some(1), None, Some("motif")),
            t(7, 11)
        )
        .await
        .is_err());
    // Une décision est en ajout seul.
    let r = sqlx::query(
        "UPDATE ent_rh_decision SET montant_centimes = 1 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(d.id)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn contestation_du_salarie() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits(&ent, &c).await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
    let p = periode_decembre(&ent, &c).await;
    let v = ent
        .rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(
                s.id,
                "retenue",
                Some(1_500),
                None,
                Some("acompte de novembre"),
            ),
            t(7, 10),
        )
        .await
        .unwrap();
    // Le salarié voit ses variables, sans paramètre d'identité ; un autre compte n'est pas salarié ici.
    let mes = ent
        .rh_mes_variables_a(c.etab, cast.prof.user_id, p.id)
        .await
        .unwrap();
    assert_eq!(mes.len(), 1);
    // La période apparaît dans mes périodes (et pas chez un autre compte).
    let mp = ent
        .rh_mes_periodes_a(c.etab, cast.prof.user_id)
        .await
        .unwrap();
    assert_eq!(mp.len(), 1);
    assert_eq!(mp[0].id, p.id);
    assert!(ent
        .rh_mes_periodes_a(c.etab, cast.parent_lea.user_id)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .rh_mes_variables_a(c.etab, cast.parent_lea.user_id, p.id)
        .await
        .is_err());
    // Un autre compte ne conteste pas la variable d'autrui (introuvable, pas « interdit »).
    assert!(matches!(
        ent.rh_contester_variable_a(c.etab, c.gest, v.id, "pas la mienne", t(7, 11))
            .await,
        Err(EntDbError::Domain(_))
    ));
    invalide(
        ent.rh_contester_variable_a(c.etab, cast.prof.user_id, v.id, " ", t(7, 11))
            .await,
    );
    let k = ent
        .rh_contester_variable_a(
            c.etab,
            cast.prof.user_id,
            v.id,
            "cet acompte a déjà été retenu",
            t(7, 11),
        )
        .await
        .unwrap();
    en_conflit(
        ent.rh_contester_variable_a(c.etab, cast.prof.user_id, v.id, "encore", t(7, 12))
            .await,
    );
    // L'arrêté attend la réponse.
    droits_arret_sans_anomalie(&ent, &c, p.id).await;
    interdit(
        ent.rh_repondre_contestation_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &ReponseBody {
                reponse: "vu".into(),
            },
            t(7, 13),
        )
        .await,
    );
    invalide(
        ent.rh_repondre_contestation_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &ReponseBody {
                reponse: " ".into(),
            },
            t(7, 13),
        )
        .await,
    );
    let r = ent
        .rh_repondre_contestation_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &ReponseBody {
                reponse: "retenue annulée, voir bulletin".into(),
            },
            t(7, 13),
        )
        .await
        .unwrap();
    assert_eq!(r.etat, "repondue");
    en_conflit(
        ent.rh_repondre_contestation_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &ReponseBody {
                reponse: "bis".into(),
            },
            t(7, 14),
        )
        .await,
    );
    assert_eq!(
        ent.rh_contestations_a(c.etab, c.gest, SEC, p.id)
            .await
            .unwrap()
            .len(),
        1
    );
    interdit(
        ent.rh_contestations_a(c.etab, cast.prof.user_id, "enseignant", p.id)
            .await,
    );
    // Après la réponse, l'arrêté passe (le salarié n'étant pas l'arrêteur).
    ent.rh_arreter_periode_a(c.etab, c.valid, COMPTA, p.id, t(7, 15))
        .await
        .unwrap();
    // Période arrêtée : plus de contestation.
    en_conflit(
        ent.rh_contester_variable_a(c.etab, cast.prof.user_id, v.id, "trop tard", t(7, 16))
            .await,
    );
}

/// L'arrêté est refusé tant qu'une contestation est ouverte.
async fn droits_arret_sans_anomalie(ent: &PgEnt, c: &Cadre, periode: Uuid) {
    en_conflit(
        ent.rh_arreter_periode_a(c.etab, c.valid, COMPTA, periode, t(7, 12))
            .await,
    );
}

#[tokio::test]
async fn controles_arret_reouverture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits(&ent, &c).await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
    let p = periode_decembre(&ent, &c).await;
    // Heure demandée et non décidée : anomalie bloquante.
    ent.rh_demander_heure_a(
        c.etab,
        c.gest,
        SEC,
        s.id,
        &DemanderHeureBody {
            le: jour(12, 2),
            nature: "supplementaire".into(),
            duree_centi: 100,
            attestee: false,
        },
        t(7, 9),
    )
    .await
    .unwrap();
    ent.rh_poser_variable_a(
        c.etab,
        c.gest,
        SEC,
        p.id,
        &pose(s.id, "retenue", Some(1_000), None, Some("acompte")),
        t(7, 10),
    )
    .await
    .unwrap();
    let a = ent
        .rh_controles_a(c.etab, c.valid, COMPTA, p.id)
        .await
        .unwrap();
    assert!(a
        .iter()
        .any(|x| x.code == "heures_non_validees" && x.gravite == "bloquante" && !x.motivee));
    interdit(
        ent.rh_controles_a(c.etab, cast.prof.user_id, "enseignant", p.id)
            .await,
    );
    en_conflit(
        ent.rh_arreter_periode_a(c.etab, c.valid, COMPTA, p.id, t(7, 11))
            .await,
    );
    interdit(
        ent.rh_arreter_periode_a(c.etab, c.gest, SEC, p.id, t(7, 11))
            .await,
    );
    // Motiver : droit d'arrêter, motif obligatoire, anomalie existante seulement, une fois.
    let m = |code: &str, motif: &str| MotiverAnomalieBody {
        code: code.into(),
        salarie_id: s.id,
        motif: motif.into(),
    };
    interdit(
        ent.rh_motiver_anomalie_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &m("heures_non_validees", "ok"),
            t(7, 12),
        )
        .await,
    );
    invalide(
        ent.rh_motiver_anomalie_a(
            c.etab,
            c.valid,
            COMPTA,
            p.id,
            &m("heures_non_validees", " "),
            t(7, 12),
        )
        .await,
    );
    invalide(
        ent.rh_motiver_anomalie_a(
            c.etab,
            c.valid,
            COMPTA,
            p.id,
            &m("double_source", "motif"),
            t(7, 12),
        )
        .await,
    );
    ent.rh_motiver_anomalie_a(
        c.etab,
        c.valid,
        COMPTA,
        p.id,
        &m("heures_non_validees", "heure reportée au mois prochain"),
        t(7, 12),
    )
    .await
    .unwrap();
    en_conflit(
        ent.rh_motiver_anomalie_a(
            c.etab,
            c.valid,
            COMPTA,
            p.id,
            &m("heures_non_validees", "bis"),
            t(7, 13),
        )
        .await,
    );
    assert!(ent
        .rh_controles_a(c.etab, c.gest, SEC, p.id)
        .await
        .unwrap()
        .iter()
        .filter(|x| x.gravite == "bloquante")
        .all(|x| x.motivee));
    // Jamais pour sa propre paie : le salarié qui aurait le droit d'arrêter ne peut pas arrêter sa période.
    donner(&ent, c.etab, cast.prof.user_id, &["paie.arreter"]).await;
    invalide(
        ent.rh_arreter_periode_a(c.etab, cast.prof.user_id, "enseignant", p.id, t(7, 14))
            .await,
    );
    // Arrêté : valide les brouillons, fige ; rejoué, rend la même période.
    let r = ent
        .rh_arreter_periode_a(c.etab, c.valid, COMPTA, p.id, t(7, 14))
        .await
        .unwrap();
    assert_eq!(r.etat, "arretee");
    let r2 = ent
        .rh_arreter_periode_a(c.etab, c.valid, COMPTA, p.id, t(7, 15))
        .await
        .unwrap();
    assert_eq!((r2.id, r2.etat.as_str()), (p.id, "arretee"));
    let l = ent.rh_variables_a(c.etab, c.gest, SEC, p.id).await.unwrap();
    assert!(l.iter().all(|v| v.etat == "validee"));
    en_conflit(
        ent.rh_poser_variable_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &pose(s.id, "retenue", Some(1), None, Some("motif")),
            t(7, 16),
        )
        .await,
    );
    let r = sqlx::query("UPDATE ent_rh_variable SET etat = 'annulee' WHERE etablissement_id = $1 AND periode_id = $2")
        .bind(c.etab)
        .bind(p.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "période arrêtée modifiée");
    // Réouverture : droit, motif, puis la période bouge de nouveau ; jamais si elle n'est pas arrêtée.
    interdit(
        ent.rh_rouvrir_periode_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &MotifBody {
                motif: "erreur".into(),
            },
            t(7, 17),
        )
        .await,
    );
    invalide(
        ent.rh_rouvrir_periode_a(
            c.etab,
            c.valid,
            COMPTA,
            p.id,
            &MotifBody { motif: " ".into() },
            t(7, 17),
        )
        .await,
    );
    let o = ent
        .rh_rouvrir_periode_a(
            c.etab,
            c.valid,
            COMPTA,
            p.id,
            &MotifBody {
                motif: "retenue erronée à corriger".into(),
            },
            t(7, 17),
        )
        .await
        .unwrap();
    assert_eq!(o.etat, "ouverte");
    en_conflit(
        ent.rh_rouvrir_periode_a(
            c.etab,
            c.valid,
            COMPTA,
            p.id,
            &MotifBody {
                motif: "encore".into(),
            },
            t(7, 18),
        )
        .await,
    );
    let v = ent.rh_variables_a(c.etab, c.gest, SEC, p.id).await.unwrap();
    ent.rh_annuler_variable_a(c.etab, c.gest, SEC, v[0].id, "retenue erronée", t(7, 18))
        .await
        .unwrap();
}
