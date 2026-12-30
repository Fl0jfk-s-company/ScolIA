//! Socle 49 (paie), lot RH24 : états mensuels vers les payeurs externes (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | payeurs : droits, vocabulaire, doublon | `payeurs` |
//! | préparation depuis le socle 15 sans nature médicale, contrôle, arrêt ★ (empreinte), gel, remise, accusé | `cycle_de_l_etat` |
//! | rectificatif lié, ligne saisie (liste fermée), retard, agents concernés | `rectificatif_saisie_et_retard` |
//! | l'agent voit et conteste avant arrêté, pas après ; la gestion répond | `agent_voit_et_conteste` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh23::engagement;
use chrono::{NaiveDate, TimeZone};
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

struct Monde {
    c: Cadre,
    agent: Uuid,
    eng: Uuid,
    payeur: Uuid,
    prof: Uuid,
}

fn payeur_body(libelle: &str) -> DeclarerPayeurBody {
    DeclarerPayeurBody {
        libelle: libelle.into(),
        nature: "eple_mutualisateur".into(),
        organisme_id: None,
        format: "demarche_en_ligne".into(),
        jour_limite: 5,
    }
}

/// Un AED d'État (régime « suivi + état » confirmé chez le mutualisateur) et deux absences de septembre : une maladie validée
/// (ne doit ressortir que comme « absence ») et une absence encore déclarée (exclue).
async fn monde(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Monde {
    let c = cadre(ent, cast).await;
    donner(
        ent,
        c.etab,
        c.gest,
        &[
            "rh.regime.confirmer",
            "rh.payeur.parametrer",
            "rh.etats.exporter",
        ],
    )
    .await;
    donner(ent, c.etab, c.valid, &["rh.etat.arreter"]).await;
    let agent = agent_de(ent, c.etab, cast.prof.user_id).await;
    let eng = engagement(ent, c.etab, agent, "aed", "etat", jour(1, 5)).await;
    let r = ent
        .rh_proposer_regime_a(
            c.etab,
            c.gest,
            SEC,
            eng,
            &ProposerRegimeBody {
                du: jour(1, 5),
                ..Default::default()
            },
            t(7, 9),
        )
        .await
        .unwrap();
    ent.rh_confirmer_regime_a(c.etab, c.gest, SEC, r.id, t(7, 10))
        .await
        .unwrap();
    let p = ent
        .rh_declarer_payeur_a(
            c.etab,
            c.gest,
            SEC,
            &payeur_body("EPLE mutualisateur"),
            t(7, 9),
        )
        .await
        .unwrap();
    for (etat, d, f) in [
        ("validee", "2026-09-10 08:00+00", "2026-09-12 17:00+00"),
        ("declaree", "2026-09-20 08:00+00", "2026-09-21 17:00+00"),
    ] {
        sqlx::query(
            "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, engagement_id, nature_id, cause, etat, debut, fin, saisie_par_user_id, saisie_canal) \
             VALUES (gen_random_uuid(), $1, $2, $3, (SELECT id FROM ent_absp_nature WHERE code = 'maladie' AND etablissement_id IS NULL), 'rh', $4, $5::timestamptz, $6::timestamptz, $7, 'agent')",
        )
        .bind(c.etab)
        .bind(agent)
        .bind(eng)
        .bind(etat)
        .bind(d)
        .bind(f)
        .bind(cast.prof.user_id)
        .execute(ent.pool_verif())
        .await
        .expect("absence de test");
    }
    Monde {
        c,
        agent,
        eng,
        payeur: p.id,
        prof: cast.prof.user_id,
    }
}

#[tokio::test]
async fn payeurs() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    interdit(
        ent.rh_declarer_payeur_a(c.etab, c.gest, SEC, &payeur_body("Rectorat"), t(7, 9))
            .await,
    );
    donner(&ent, c.etab, c.gest, &["rh.payeur.parametrer"]).await;
    invalide(
        ent.rh_declarer_payeur_a(
            c.etab,
            c.gest,
            SEC,
            &DeclarerPayeurBody {
                nature: "organisme_gestion".into(),
                ..payeur_body("X")
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_payeur_a(
            c.etab,
            c.gest,
            SEC,
            &DeclarerPayeurBody {
                format: "papier".into(),
                ..payeur_body("X")
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_payeur_a(
            c.etab,
            c.gest,
            SEC,
            &DeclarerPayeurBody {
                jour_limite: 31,
                ..payeur_body("X")
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_payeur_a(c.etab, c.gest, SEC, &payeur_body("  "), t(7, 9))
            .await,
    );
    ent.rh_declarer_payeur_a(c.etab, c.gest, SEC, &payeur_body("Rectorat"), t(7, 9))
        .await
        .unwrap();
    en_conflit(
        ent.rh_declarer_payeur_a(c.etab, c.gest, SEC, &payeur_body("Rectorat"), t(7, 9))
            .await,
    );
    assert_eq!(
        ent.rh_payeurs_a(c.etab, c.gest, SEC).await.unwrap().len(),
        1
    );
    interdit(
        ent.rh_payeurs_a(c.etab, cast.prof.user_id, "enseignant")
            .await,
    );
}

#[tokio::test]
async fn cycle_de_l_etat() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let m = monde(&ent, &cast).await;
    let c = &m.c;
    let prep = PreparerEtatBody { mois: jour(9, 1) };
    invalide(
        ent.rh_preparer_etat_a(
            c.etab,
            c.gest,
            SEC,
            m.payeur,
            &PreparerEtatBody { mois: jour(9, 15) },
            t(7, 9),
        )
        .await,
    );
    interdit(
        ent.rh_preparer_etat_a(c.etab, c.valid, COMPTA, m.payeur, &prep, t(7, 9))
            .await,
    );
    let e = ent
        .rh_preparer_etat_a(c.etab, c.gest, SEC, m.payeur, &prep, t(7, 9))
        .await
        .unwrap();
    // Depuis le socle 15 : une seule ligne (la maladie validée), réduite à « absence » ; la déclarée est exclue.
    assert_eq!(e.etat, "prepare");
    assert_eq!(e.lignes.len(), 1);
    let l = &e.lignes[0];
    assert_eq!(
        (l.nature_code.as_str(), l.origine.as_str(), l.du, l.au),
        ("absence", "absence_socle15", jour(9, 10), jour(9, 12))
    );
    assert_eq!(l.engagement_id, m.eng);
    en_conflit(
        ent.rh_preparer_etat_a(c.etab, c.gest, SEC, m.payeur, &prep, t(7, 9))
            .await,
    );
    // Arrêter avant le contrôle : conflit ; sans le droit : refus.
    en_conflit(
        ent.rh_arreter_etat_a(c.etab, c.valid, COMPTA, e.id, t(7, 10))
            .await,
    );
    assert!(ent
        .rh_controler_etat_a(c.etab, c.gest, SEC, e.id)
        .await
        .unwrap()
        .is_empty());
    interdit(
        ent.rh_arreter_etat_a(c.etab, c.gest, SEC, e.id, t(7, 10))
            .await,
    );
    let a = ent
        .rh_arreter_etat_a(c.etab, c.valid, COMPTA, e.id, t(7, 10))
        .await
        .unwrap();
    assert_eq!(a.etat, "arrete");
    let empreinte = a.empreinte.clone().unwrap();
    assert_eq!(empreinte.len(), 64);
    assert_eq!(
        empreinte,
        crate::paie_rh24::empreinte_contenu(m.payeur, jour(9, 1), 0, &a.lignes)
    );
    // Gel : plus de saisie, plus de retrait, plus de contrôle ; le SQL direct est refusé par les déclencheurs.
    en_conflit(
        ent.rh_saisir_ligne_etat_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &SaisirLigneEtatBody {
                engagement_id: m.eng,
                nature_code: "service_fait".into(),
                du: jour(9, 1),
                au: jour(9, 30),
                heures_centiemes: Some(15_000),
                quantite: None,
            },
            t(7, 10),
        )
        .await,
    );
    en_conflit(ent.rh_retirer_ligne_etat_a(c.etab, c.gest, SEC, l.id).await);
    en_conflit(ent.rh_controler_etat_a(c.etab, c.gest, SEC, e.id).await);
    assert!(
        sqlx::query("UPDATE ent_rh_etat_payeur SET empreinte = repeat('a', 64) WHERE id = $1")
            .bind(e.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_rh_etat_payeur_ligne SET nature_code = 'greve' WHERE id = $1")
            .bind(l.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_rh_etat_payeur WHERE id = $1")
        .bind(e.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // Remise, accusé.
    en_conflit(
        ent.rh_accuser_etat_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &AccuserEtatBody {
                accuse_ref: "AR-1".into(),
            },
            t(8, 9),
        )
        .await,
    );
    let r = ent
        .rh_remettre_etat_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &RemettreEtatBody { accuse_ref: None },
            t(8, 9),
        )
        .await
        .unwrap();
    assert_eq!(r.etat, "remis");
    en_conflit(
        ent.rh_remettre_etat_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &RemettreEtatBody { accuse_ref: None },
            t(8, 9),
        )
        .await,
    );
    invalide(
        ent.rh_accuser_etat_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &AccuserEtatBody {
                accuse_ref: "  ".into(),
            },
            t(8, 10),
        )
        .await,
    );
    let k = ent
        .rh_accuser_etat_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &AccuserEtatBody {
                accuse_ref: "AR-1".into(),
            },
            t(8, 10),
        )
        .await
        .unwrap();
    assert_eq!(k.etat, "accuse");
    assert_eq!(
        k.empreinte.as_deref(),
        Some(empreinte.as_str()),
        "l'empreinte ne change pas à la remise"
    );
    // État remis ou accusé : jamais en retard.
    assert!(ent
        .rh_etats_en_retard_a(c.etab, c.gest, SEC, t(30, 9))
        .await
        .unwrap()
        .is_empty());
    // Un état vide est signalé par le contrôle et ne s'arrête pas.
    let vide = ent
        .rh_preparer_etat_a(
            c.etab,
            c.gest,
            SEC,
            m.payeur,
            &PreparerEtatBody { mois: jour(8, 1) },
            t(7, 9),
        )
        .await
        .unwrap();
    assert!(vide.lignes.is_empty());
    let an = ent
        .rh_controler_etat_a(c.etab, c.gest, SEC, vide.id)
        .await
        .unwrap();
    assert_eq!(
        an.iter().map(|x| x.code.as_str()).collect::<Vec<_>>(),
        vec!["etat_vide"]
    );
    en_conflit(
        ent.rh_arreter_etat_a(c.etab, c.valid, COMPTA, vide.id, t(7, 10))
            .await,
    );
}

#[tokio::test]
async fn rectificatif_saisie_et_retard() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let m = monde(&ent, &cast).await;
    let c = &m.c;
    let e = ent
        .rh_preparer_etat_a(
            c.etab,
            c.gest,
            SEC,
            m.payeur,
            &PreparerEtatBody { mois: jour(9, 1) },
            t(7, 9),
        )
        .await
        .unwrap();
    // Un état non arrêté ne se « rectifie » pas.
    en_conflit(
        ent.rh_rectifier_etat_a(c.etab, c.gest, SEC, e.id, t(7, 9))
            .await,
    );
    ent.rh_controler_etat_a(c.etab, c.gest, SEC, e.id)
        .await
        .unwrap();
    ent.rh_arreter_etat_a(c.etab, c.valid, COMPTA, e.id, t(7, 10))
        .await
        .unwrap();
    let r = ent
        .rh_rectifier_etat_a(c.etab, c.gest, SEC, e.id, t(7, 11))
        .await
        .unwrap();
    assert_eq!(
        (r.rang, r.rectifie_id, r.etat.as_str()),
        (1, Some(e.id), "prepare")
    );
    assert_eq!(
        r.lignes.len(),
        1,
        "les lignes de l'état rectifié sont reprises"
    );
    // Un seul rectificatif ouvert à la fois sur le dernier état du mois.
    en_conflit(
        ent.rh_rectifier_etat_a(c.etab, c.gest, SEC, e.id, t(7, 11))
            .await,
    );
    // Saisie : liste fermée (aucune nature médicale), dans le mois, engagement suivi chez ce payeur.
    let ligne = |nature: &str, du: NaiveDate, au: NaiveDate, eng: Uuid| SaisirLigneEtatBody {
        engagement_id: eng,
        nature_code: nature.into(),
        du,
        au,
        heures_centiemes: Some(15_000),
        quantite: None,
    };
    invalide(
        ent.rh_saisir_ligne_etat_a(
            c.etab,
            c.gest,
            SEC,
            r.id,
            &ligne("maladie", jour(9, 1), jour(9, 30), m.eng),
            t(7, 12),
        )
        .await,
    );
    invalide(
        ent.rh_saisir_ligne_etat_a(
            c.etab,
            c.gest,
            SEC,
            r.id,
            &ligne("service_fait", jour(8, 31), jour(9, 30), m.eng),
            t(7, 12),
        )
        .await,
    );
    invalide(
        ent.rh_saisir_ligne_etat_a(
            c.etab,
            c.gest,
            SEC,
            r.id,
            &ligne("service_fait", jour(9, 30), jour(9, 1), m.eng),
            t(7, 12),
        )
        .await,
    );
    let autre = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let sans_regime = engagement(&ent, c.etab, autre, "aed", "etat", jour(1, 5)).await;
    invalide(
        ent.rh_saisir_ligne_etat_a(
            c.etab,
            c.gest,
            SEC,
            r.id,
            &ligne("service_fait", jour(9, 1), jour(9, 30), sans_regime),
            t(7, 12),
        )
        .await,
    );
    interdit(
        ent.rh_saisir_ligne_etat_a(
            c.etab,
            c.valid,
            COMPTA,
            r.id,
            &ligne("service_fait", jour(9, 1), jour(9, 30), m.eng),
            t(7, 12),
        )
        .await,
    );
    let l = ent
        .rh_saisir_ligne_etat_a(
            c.etab,
            c.gest,
            SEC,
            r.id,
            &ligne("service_fait", jour(9, 1), jour(9, 30), m.eng),
            t(7, 12),
        )
        .await
        .unwrap();
    assert_eq!(
        (l.nature_code.as_str(), l.origine.as_str()),
        ("service_fait", "saisie")
    );
    // Contrôle puis modification : l'état revient à « préparé ».
    assert!(ent
        .rh_controler_etat_a(c.etab, c.gest, SEC, r.id)
        .await
        .unwrap()
        .is_empty());
    ent.rh_saisir_ligne_etat_a(
        c.etab,
        c.gest,
        SEC,
        r.id,
        &ligne("formation", jour(9, 14), jour(9, 14), m.eng),
        t(7, 12),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.rh_etat_payeur_a(c.etab, c.gest, SEC, r.id, t(7, 12))
            .await
            .unwrap()
            .etat,
        "prepare"
    );
    // Retard (R-RH86) : limite = le 5 du mois suivant (5 octobre) ; au 7 décembre le rectificatif non remis est en retard.
    // L'original arrêté mais non remis est lui aussi en retard.
    let mut retard = ent
        .rh_etats_en_retard_a(c.etab, c.gest, SEC, t(7, 12))
        .await
        .unwrap();
    retard.sort();
    let mut attendu = vec![e.id, r.id];
    attendu.sort();
    assert_eq!(retard, attendu);
    assert!(ent
        .rh_etats_en_retard_a(
            c.etab,
            c.gest,
            SEC,
            chrono::Utc.with_ymd_and_hms(2026, 10, 5, 8, 0, 0).unwrap()
        )
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.rh_agents_etat_en_retard_a(c.etab, c.gest, SEC, r.id, t(7, 12))
            .await
            .unwrap(),
        vec![m.prof]
    );
    assert!(ent
        .rh_agents_etat_en_retard_a(
            c.etab,
            c.gest,
            SEC,
            r.id,
            chrono::Utc.with_ymd_and_hms(2026, 10, 1, 8, 0, 0).unwrap()
        )
        .await
        .unwrap()
        .is_empty());
    // Tableau du mois : l'original et le rectificatif, avec l'indicateur de retard.
    let tab = ent
        .rh_etats_du_mois_a(c.etab, c.gest, SEC, jour(9, 1), t(7, 12))
        .await
        .unwrap();
    assert_eq!(tab.len(), 2);
    assert!(tab[0].en_retard && tab[1].en_retard);
    let _ = m.agent;
}

#[tokio::test]
async fn agent_voit_et_conteste() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let m = monde(&ent, &cast).await;
    let c = &m.c;
    let e = ent
        .rh_preparer_etat_a(
            c.etab,
            c.gest,
            SEC,
            m.payeur,
            &PreparerEtatBody { mois: jour(9, 1) },
            t(7, 9),
        )
        .await
        .unwrap();
    // L'agent voit son état avant arrêté, pas celui des autres.
    let mon = ent
        .rh_mon_etat_service_a(c.etab, m.prof, jour(9, 1))
        .await
        .unwrap();
    assert_eq!(mon.len(), 1);
    assert_eq!(mon[0].lignes.len(), 1);
    assert!(ent
        .rh_mon_etat_service_a(c.etab, cast.cpe.user_id, jour(9, 1))
        .await
        .is_err());
    // Il conteste : objet de 3 à 300 caractères ; un tiers ne le peut pas.
    let l = e.lignes[0].id;
    invalide(
        ent.rh_contester_etat_a(
            c.etab,
            m.prof,
            e.id,
            &ContesterEtatBody {
                ligne_id: Some(l),
                objet: "x".into(),
            },
            t(7, 10),
        )
        .await,
    );
    assert!(ent
        .rh_contester_etat_a(
            c.etab,
            cast.cpe.user_id,
            e.id,
            &ContesterEtatBody {
                ligne_id: None,
                objet: "Heures fausses".into()
            },
            t(7, 10)
        )
        .await
        .is_err());
    let k = ent
        .rh_contester_etat_a(
            c.etab,
            m.prof,
            e.id,
            &ContesterEtatBody {
                ligne_id: Some(l),
                objet: "Cette absence est le 11, pas le 10".into(),
            },
            t(7, 10),
        )
        .await
        .unwrap();
    // La ligne contestée ne se retire pas tant que la contestation existe.
    assert!(ent
        .rh_retirer_ligne_etat_a(c.etab, c.gest, SEC, l)
        .await
        .is_err());
    assert_eq!(
        ent.rh_contestations_etat_a(c.etab, c.gest, SEC, e.id)
            .await
            .unwrap()
            .len(),
        1
    );
    interdit(
        ent.rh_traiter_contestation_a(
            c.etab,
            m.prof,
            "enseignant",
            k.id,
            &TraiterContestationBody {
                reponse: "Corrigé".into(),
            },
            t(7, 11),
        )
        .await,
    );
    ent.rh_traiter_contestation_a(
        c.etab,
        c.gest,
        SEC,
        k.id,
        &TraiterContestationBody {
            reponse: "Corrigé dans l'état".into(),
        },
        t(7, 11),
    )
    .await
    .unwrap();
    en_conflit(
        ent.rh_traiter_contestation_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &TraiterContestationBody {
                reponse: "Encore".into(),
            },
            t(7, 11),
        )
        .await,
    );
    let liste = ent
        .rh_contestations_etat_a(c.etab, c.gest, SEC, e.id)
        .await
        .unwrap();
    assert!(liste[0].traitee);
    // Après l'arrêté : plus de contestation, on demande un rectificatif.
    ent.rh_controler_etat_a(c.etab, c.gest, SEC, e.id)
        .await
        .unwrap();
    ent.rh_arreter_etat_a(c.etab, c.valid, COMPTA, e.id, t(7, 12))
        .await
        .unwrap();
    en_conflit(
        ent.rh_contester_etat_a(
            c.etab,
            m.prof,
            e.id,
            &ContesterEtatBody {
                ligne_id: None,
                objet: "Trop tard".into(),
            },
            t(7, 13),
        )
        .await,
    );
}
