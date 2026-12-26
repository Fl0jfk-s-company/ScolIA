//! Socle 49 (paie), lots RH17c et RH18c : DSN enregistrées, déposées, retours, taux de prélèvement (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | droits `paie.dsn.generer` et `paie.dsn.deposer`, aucun par défaut | `droits_et_validation` |
//! | R-RH55 : bloquante = jamais déposable ; non bloquante motivée avant dépôt | `bloquante_et_motivation` |
//! | R-RH61 : annule et remplace au rang suivant, un seul par mois et rang | `annule_et_remplace` |
//! | retours : empreinte, états, tâches sans donnée personnelle, taux reçus en ajout seul | `retours_et_taux` |
//! | gardes SQL : machine d'états, contenu figé, retours ajout seul | `gardes_sql` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

fn empreinte() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// Une DSN de novembre 2026 ; le mois change à chaque test pour ne pas heurter l'unicité (la base de labo est partagée).
fn corps(annee: i32, mois: i32, anomalies: Vec<AnomalieDsnBody>) -> EnregistrerDsnBody {
    EnregistrerDsnBody {
        annee,
        mois,
        nature: "mensuelle".into(),
        employeur_id: None,
        salarie_id: None,
        type_declaration: "normale".into(),
        norme: "P26V01".into(),
        rang: 0,
        annule_remplace_id: None,
        objet_id: None,
        empreinte: empreinte(),
        environnement: "test_editeur".into(),
        anomalies,
    }
}

fn anomalie(code: &str, gravite: &str) -> AnomalieDsnBody {
    AnomalieDsnBody {
        code: code.into(),
        gravite: gravite.into(),
        rubrique: "S21.G00.30.001".into(),
    }
}

/// Mois neuf pour le test : l'unicité couvre (établissement, année, mois, nature, rang, environnement).
fn mois_neuf() -> (i32, i32) {
    let n = (Uuid::new_v4().as_u128() % (12 * 70)) as i32;
    (2030 + n / 12, 1 + n % 12)
}

/// Mois déjà écoulé : un dépôt ne se date jamais avant le mois déclaré (une année par test, pour ne pas se gêner).
fn mois_passe(annee: i32) -> (i32, i32) {
    (annee, 1 + (Uuid::new_v4().as_u128() % 12) as i32)
}

async fn preparer(ent: &PgEnt, c: &Cadre) {
    donner(ent, c.etab, c.gest, &["paie.dsn.generer"]).await;
    donner(ent, c.etab, c.valid, &["paie.dsn.deposer"]).await;
}

#[tokio::test]
async fn droits_et_validation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let (a, m) = mois_neuf();
    interdit(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &corps(a, m, vec![]), t(8, 9))
            .await,
    );
    interdit(ent.dsn_lister_a(c.etab, c.gest, SEC).await);
    preparer(&ent, &c).await;
    let mut x = corps(a, m, vec![]);
    x.norme = "P99".into();
    invalide(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &x, t(8, 9))
            .await,
    );
    let mut x = corps(a, m, vec![]);
    x.empreinte = "abc".into();
    invalide(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &x, t(8, 9))
            .await,
    );
    let mut x = corps(a, m, vec![]);
    x.rang = 1;
    invalide(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &x, t(8, 9))
            .await,
    );
    invalide(
        ent.dsn_enregistrer_a(
            c.etab,
            c.gest,
            SEC,
            &corps(a, m, vec![anomalie("minuscule", "bloquante")]),
            t(8, 9),
        )
        .await,
    );
    invalide(
        ent.dsn_enregistrer_a(
            c.etab,
            c.gest,
            SEC,
            &corps(a, m, vec![anomalie("CODE_OK", "grave")]),
            t(8, 9),
        )
        .await,
    );
    invalide(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &corps(a, 13, vec![]), t(8, 9))
            .await,
    );
    let d = ent
        .dsn_enregistrer_a(c.etab, c.gest, SEC, &corps(a, m, vec![]), t(8, 9))
        .await
        .unwrap();
    assert_eq!(d.etat, "controlee");
    let liste = ent.dsn_lister_a(c.etab, c.gest, SEC).await.unwrap();
    assert!(liste.iter().any(|x| x.id == d.id));
    // le droit de déposer lit aussi la liste, mais n'enregistre pas
    assert!(ent.dsn_lister_a(c.etab, c.valid, SEC).await.is_ok());
    interdit(
        ent.dsn_enregistrer_a(c.etab, c.valid, SEC, &corps(a, m, vec![]), t(8, 9))
            .await,
    );
    // le droit d'enregistrer ne dépose pas
    interdit(
        ent.dsn_deposer_a(
            c.etab,
            c.gest,
            SEC,
            d.id,
            &DeposerDsnBody {
                deposee_le: jour(12, 8),
                motivations: vec![],
            },
        )
        .await,
    );
}

#[tokio::test]
async fn bloquante_et_motivation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let (a, m) = mois_neuf();
    // une anomalie bloquante : DSN « generee », jamais déposable
    let g = ent
        .dsn_enregistrer_a(
            c.etab,
            c.gest,
            SEC,
            &corps(a, m, vec![anomalie("SIRET_INVALIDE", "bloquante")]),
            t(8, 9),
        )
        .await
        .unwrap();
    assert_eq!((g.etat.as_str(), g.controle_bloquants), ("generee", 1));
    let depot = DeposerDsnBody {
        deposee_le: jour(12, 8),
        motivations: vec![],
    };
    en_conflit(ent.dsn_deposer_a(c.etab, c.valid, SEC, g.id, &depot).await);
    // la garde SQL refuse aussi un état « controlee » avec une bloquante
    let r = sqlx::query("UPDATE ent_dsn_declaration SET etat = 'controlee' WHERE id = $1")
        .bind(g.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
    // refaire la DSN corrigée : la fautive, jamais déposée, est abandonnée
    let refaite = ent
        .dsn_enregistrer_a(c.etab, c.gest, SEC, &corps(a, m, vec![]), t(8, 10))
        .await
        .unwrap();
    assert_eq!(refaite.etat, "controlee");
    let l = ent.dsn_lister_a(c.etab, c.gest, SEC).await.unwrap();
    assert!(l.iter().any(|d| d.id == g.id && d.etat == "abandonnee"));
    // une non bloquante : contrôlée, mais le dépôt exige sa motivation
    let (a2, m2) = mois_passe(2024);
    let n = ent
        .dsn_enregistrer_a(
            c.etab,
            c.gest,
            SEC,
            &corps(a2, m2, vec![anomalie("NIR_CLE_INVALIDE", "non_bloquante")]),
            t(8, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        (n.etat.as_str(), n.controle_non_bloquants),
        ("controlee", 1)
    );
    invalide(ent.dsn_deposer_a(c.etab, c.valid, SEC, n.id, &depot).await);
    invalide(
        ent.dsn_deposer_a(
            c.etab,
            c.valid,
            SEC,
            n.id,
            &DeposerDsnBody {
                deposee_le: jour(12, 8),
                motivations: vec![MotivationDsnBody {
                    code: "NIR_CLE_INVALIDE".into(),
                    motif: "x".into(),
                }],
            },
        )
        .await,
    );
    let ok = ent
        .dsn_deposer_a(
            c.etab,
            c.valid,
            SEC,
            n.id,
            &DeposerDsnBody {
                deposee_le: jour(12, 8),
                motivations: vec![MotivationDsnBody {
                    code: "NIR_CLE_INVALIDE".into(),
                    motif: "NIR provisoire d'un salarié étranger".into(),
                }],
            },
        )
        .await
        .unwrap();
    assert_eq!(ok.etat, "deposee");
    assert_eq!(ok.deposee_le, Some(jour(12, 8)));
    let motive: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_dsn_anomalie WHERE declaration_id = $1 AND motif IS NOT NULL AND motive_par_user_id = $2")
        .bind(n.id)
        .bind(c.valid)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(motive, 1);
    // déjà déposée : on ne dépose pas deux fois
    en_conflit(ent.dsn_deposer_a(c.etab, c.valid, SEC, n.id, &depot).await);
    // inconnue
    assert!(ent
        .dsn_deposer_a(c.etab, c.valid, SEC, Uuid::new_v4(), &depot)
        .await
        .is_err());
}

#[tokio::test]
async fn annule_et_remplace() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let (a, m) = mois_neuf();
    let d0 = ent
        .dsn_enregistrer_a(c.etab, c.gest, SEC, &corps(a, m, vec![]), t(8, 9))
        .await
        .unwrap();
    en_conflit(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &corps(a, m, vec![]), t(8, 9))
            .await,
    );
    let mut r = corps(a, m, vec![]);
    r.type_declaration = "annule_remplace".into();
    r.rang = 1;
    r.annule_remplace_id = Some(d0.id);
    let d1 = ent
        .dsn_enregistrer_a(c.etab, c.gest, SEC, &r, t(8, 10))
        .await
        .unwrap();
    assert_eq!(
        (d1.rang, d1.type_declaration.as_str()),
        (1, "annule_remplace")
    );
    // même rang une seconde fois : conflit ; rang sauté ou autre mois : refus
    r.empreinte = empreinte();
    en_conflit(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &r, t(8, 11))
            .await,
    );
    r.rang = 3;
    invalide(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &r, t(8, 11))
            .await,
    );
    let mut autre = corps(a, if m == 1 { 2 } else { 1 }, vec![]);
    autre.type_declaration = "annule_remplace".into();
    autre.rang = 1;
    autre.annule_remplace_id = Some(d0.id);
    invalide(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &autre, t(8, 11))
            .await,
    );
    // le néant est mensuel
    let mut n = corps(a, m, vec![]);
    n.type_declaration = "neant".into();
    n.nature = "arret".into();
    invalide(
        ent.dsn_enregistrer_a(c.etab, c.gest, SEC, &n, t(8, 11))
            .await,
    );
}

#[tokio::test]
async fn retours_et_taux() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let (a, m) = mois_passe(2025);
    let body = corps(a, m, vec![]);
    let d = ent
        .dsn_enregistrer_a(c.etab, c.gest, SEC, &body, t(8, 9))
        .await
        .unwrap();
    let retour = |nature: &str, emp: &str| RetourDsnBody {
        nature: nature.into(),
        empreinte_declaration: emp.into(),
        recu_le: jour(12, 9),
        objet_id: None,
        anomalies: vec![],
        taux: vec![],
    };
    // pas encore déposée
    en_conflit(
        ent.dsn_retour_a(
            c.etab,
            c.valid,
            SEC,
            d.id,
            &retour("accuse", &body.empreinte),
            t(9, 9),
        )
        .await,
    );
    ent.dsn_deposer_a(
        c.etab,
        c.valid,
        SEC,
        d.id,
        &DeposerDsnBody {
            deposee_le: jour(12, 8),
            motivations: vec![],
        },
    )
    .await
    .unwrap();
    interdit(
        ent.dsn_retour_a(
            c.etab,
            c.gest,
            SEC,
            d.id,
            &retour("accuse", &body.empreinte),
            t(9, 9),
        )
        .await,
    );
    // retour d'une autre déclaration
    invalide(
        ent.dsn_retour_a(
            c.etab,
            c.valid,
            SEC,
            d.id,
            &retour("accuse", &empreinte()),
            t(9, 9),
        )
        .await,
    );
    // retour daté avant le dépôt
    let mut avant = retour("accuse", &body.empreinte);
    avant.recu_le = jour(12, 7);
    invalide(
        ent.dsn_retour_a(c.etab, c.valid, SEC, d.id, &avant, t(9, 9))
            .await,
    );
    let acc = ent
        .dsn_retour_a(
            c.etab,
            c.valid,
            SEC,
            d.id,
            &retour("accuse", &body.empreinte),
            t(9, 9),
        )
        .await
        .unwrap();
    assert_eq!(acc.etat, "deposee");
    // bilan avec une non bloquante : acceptée, une tâche sans identité
    let mut bilan = retour("bilan", &body.empreinte);
    bilan.anomalies = vec![AnomalieRetourBody {
        code: "CTL_12".into(),
        gravite: "non_bloquante".into(),
        rubrique: "S21.G00.40.004".into(),
        salarie_id: Some(s.id),
    }];
    let b = ent
        .dsn_retour_a(c.etab, c.valid, SEC, d.id, &bilan, t(9, 10))
        .await
        .unwrap();
    assert_eq!(b.etat, "acceptee");
    assert_eq!(b.taches.len(), 1);
    assert_eq!(b.taches[0].echeance, jour(12, 19));
    assert_eq!(b.taches[0].salarie_id, Some(s.id));
    // un second bilan n'est plus attendu
    en_conflit(
        ent.dsn_retour_a(c.etab, c.valid, SEC, d.id, &bilan, t(9, 11))
            .await,
    );
    // personne n'enregistre son propre taux
    let mut sien = retour("crm_nominatif", &body.empreinte);
    let a_valid = agent_de(&ent, c.etab, c.valid).await;
    let soi = salarie(&ent, &c, a_valid).await;
    sien.taux = vec![TauxPasBody {
        salarie_id: soi.id,
        taux_centiemes: 0,
        date_effet: jour(9, 1),
    }];
    en_conflit(
        ent.dsn_retour_a(c.etab, c.valid, SEC, d.id, &sien, t(9, 12))
            .await,
    );
    // CRM nominatif : bornes, salarié inconnu, puis enregistrement et doublon
    let mut crm = retour("crm_nominatif", &body.empreinte);
    crm.taux = vec![TauxPasBody {
        salarie_id: s.id,
        taux_centiemes: 10_001,
        date_effet: jour(9, 1),
    }];
    invalide(
        ent.dsn_retour_a(c.etab, c.valid, SEC, d.id, &crm, t(9, 12))
            .await,
    );
    crm.taux = vec![TauxPasBody {
        salarie_id: Uuid::new_v4(),
        taux_centiemes: 700,
        date_effet: jour(9, 1),
    }];
    invalide(
        ent.dsn_retour_a(c.etab, c.valid, SEC, d.id, &crm, t(9, 12))
            .await,
    );
    crm.taux = vec![TauxPasBody {
        salarie_id: s.id,
        taux_centiemes: 1050,
        date_effet: jour(9, 1),
    }];
    let r = ent
        .dsn_retour_a(c.etab, c.valid, SEC, d.id, &crm, t(9, 12))
        .await
        .unwrap();
    assert_eq!((r.etat.as_str(), r.taux_enregistres), ("acceptee", 1));
    en_conflit(
        ent.dsn_retour_a(c.etab, c.valid, SEC, d.id, &crm, t(9, 13))
            .await,
    );
    // les taux sont en ajout seul
    let r = sqlx::query("UPDATE ent_paie_taux_pas SET taux_centiemes = 0 WHERE salarie_id = $1")
        .bind(s.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn gardes_sql() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let (a, m) = mois_neuf();
    let d = ent
        .dsn_enregistrer_a(c.etab, c.gest, SEC, &corps(a, m, vec![]), t(8, 9))
        .await
        .unwrap();
    let pool = ent.pool_verif();
    // saut d'état et retour en arrière
    assert!(
        sqlx::query("UPDATE ent_dsn_declaration SET etat = 'acceptee' WHERE id = $1")
            .bind(d.id)
            .execute(pool)
            .await
            .is_err()
    );
    // contenu figé
    assert!(
        sqlx::query("UPDATE ent_dsn_declaration SET empreinte = $2 WHERE id = $1")
            .bind(d.id)
            .bind(empreinte())
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        // un autre mois que le sien : le mois tiré au sort peut être janvier
        sqlx::query("UPDATE ent_dsn_declaration SET mois = CASE WHEN mois = 1 THEN 2 ELSE 1 END WHERE id = $1")
            .bind(d.id)
            .execute(pool)
            .await
            .is_err()
    );
    // aucune suppression
    assert!(sqlx::query("DELETE FROM ent_dsn_declaration WHERE id = $1")
        .bind(d.id)
        .execute(pool)
        .await
        .is_err());
}
