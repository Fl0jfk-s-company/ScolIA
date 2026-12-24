//! Socle 49 (paie), lot RH3a : compteurs de congés/repos/heures/CET et régime de temps (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | types de compteurs : droits, unités, doublon ; lecture par `rh.dossier.lire` | `types_de_compteur` |
//! | mouvements : signes, motif de correction, recalage réservé, solde jamais négatif (sauf heures annualisées) | `mouvements_et_soldes` |
//! | §22.2 « mes soldes » sans identifiant ; journal sans solde ni motif en clair | `mes_soldes_et_journal` |
//! | régime de temps : contrat signé, annualisé avec heures, périodes bornées, clôture de la précédente | `regime_de_temps` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdi, droits_contrat, signature};
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

pub(crate) fn mvt(origine: &str, q: i64, motif: Option<&str>) -> MouvementCompteurBody {
    MouvementCompteurBody {
        origine: origine.into(),
        date: jour(9, 15),
        quantite_milli: q,
        motif: motif.map(Into::into),
    }
}

/// Droit de gestion du temps pour le secrétariat ; déclare les types utiles (idempotent entre tests).
pub(crate) async fn preparer(ent: &PgEnt, c: &Cadre) {
    donner(ent, c.etab, c.gest, &["rh.temps.gerer"]).await;
    for (code, unite) in [("cp", "jours"), ("heures_annualisees", "heures")] {
        let r = ent
            .rh_declarer_compteur_a(
                c.etab,
                c.gest,
                SEC,
                &DeclarerCompteurBody {
                    code: code.into(),
                    libelle: format!("Compteur {code}"),
                    unite: unite.into(),
                },
                t(7, 9),
            )
            .await;
        match r {
            Ok(_) | Err(EntDbError::Refus(_, _)) => {}
            Err(e) => panic!("déclaration : {e:?}"),
        }
    }
}

fn solde(l: &[SoldeDto], code: &str) -> i64 {
    l.iter().find(|s| s.code == code).unwrap().solde_milli
}

#[tokio::test]
async fn types_de_compteur() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    // Sans le droit : refus.
    let corps = |code: &str, unite: &str| DeclarerCompteurBody {
        code: code.into(),
        libelle: "Congés payés".into(),
        unite: unite.into(),
    };
    interdit(
        ent.rh_declarer_compteur_a(c.etab, c.gest, SEC, &corps("repos", "jours"), t(7, 9))
            .await,
    );
    preparer(&ent, &c).await;
    invalide(
        ent.rh_declarer_compteur_a(c.etab, c.gest, SEC, &corps("inconnu", "jours"), t(7, 9))
            .await,
    );
    // Unités : cp en jours seulement ; heures annualisées en heures seulement.
    invalide(
        ent.rh_declarer_compteur_a(c.etab, c.gest, SEC, &corps("cp", "heures"), t(7, 9))
            .await,
    );
    invalide(
        ent.rh_declarer_compteur_a(
            c.etab,
            c.gest,
            SEC,
            &corps("heures_annualisees", "jours"),
            t(7, 9),
        )
        .await,
    );
    // Libellé vide.
    invalide(
        ent.rh_declarer_compteur_a(
            c.etab,
            c.gest,
            SEC,
            &DeclarerCompteurBody {
                libelle: "  ".into(),
                ..corps("repos", "jours")
            },
            t(7, 9),
        )
        .await,
    );
    // Doublon : conflit.
    en_conflit(
        ent.rh_declarer_compteur_a(c.etab, c.gest, SEC, &corps("cp", "jours"), t(7, 9))
            .await,
    );
    // Lecture : la comptabilité sans droit n'y a pas accès ; avec rh.dossier.lire, oui.
    interdit(
        ent.rh_types_compteur_a(c.etab, cast.prof.user_id, "enseignant")
            .await,
    );
    donner(&ent, c.etab, c.valid, &["rh.dossier.lire"]).await;
    let l = ent
        .rh_types_compteur_a(c.etab, c.valid, COMPTA)
        .await
        .unwrap();
    assert!(l.iter().any(|t| t.code == "cp" && t.unite == "jours"));
}

#[tokio::test]
async fn mouvements_et_soldes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let mv = |o: &str, q: i64, m: Option<&str>| (o.to_string(), mvt(o, q, m));
    let (o, b) = mv("acquisition", 2_500, None);
    // Droit : la comptabilité n'a pas rh.temps.gerer.
    interdit(
        ent.rh_mouvement_compteur_a(c.etab, c.valid, COMPTA, s.id, "cp", &b, t(7, 10))
            .await,
    );
    assert_eq!(o, "acquisition");
    let r = ent
        .rh_mouvement_compteur_a(c.etab, c.gest, SEC, s.id, "cp", &b, t(7, 10))
        .await
        .unwrap();
    assert_eq!(r.solde_milli, 2_500);
    // Une prise de 1 jour : le serveur donne le signe.
    let r = ent
        .rh_mouvement_compteur_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            "cp",
            &mvt("prise", 1_000, None),
            t(7, 11),
        )
        .await
        .unwrap();
    assert_eq!(r.solde_milli, 1_500);
    // Quantité négative pour une prise, nulle, origine inconnue, recalage réservé : refus.
    for b in [
        mvt("prise", -1_000, None),
        mvt("acquisition", 0, None),
        mvt("acquisition", -5, None),
        mvt("autre", 1_000, None),
        mvt("recalage_paie", 1_000, None),
        mvt("correction", 100, None),
        mvt("correction", 100, Some("  ")),
        mvt("acquisition", 2_000_000_000, None),
    ] {
        invalide(
            ent.rh_mouvement_compteur_a(c.etab, c.gest, SEC, s.id, "cp", &b, t(7, 12))
                .await,
        );
    }
    // Solde jamais négatif sur un compteur de congés.
    en_conflit(
        ent.rh_mouvement_compteur_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            "cp",
            &mvt("prise", 1_501, None),
            t(7, 12),
        )
        .await,
    );
    en_conflit(
        ent.rh_mouvement_compteur_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            "cp",
            &mvt("correction", -1_501, Some("erreur de saisie")),
            t(7, 12),
        )
        .await,
    );
    // Correction motivée à la baisse, puis reprise.
    let r = ent
        .rh_mouvement_compteur_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            "cp",
            &mvt("correction", -500, Some("double saisie")),
            t(7, 13),
        )
        .await
        .unwrap();
    assert_eq!(r.solde_milli, 1_000);
    let r = ent
        .rh_mouvement_compteur_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            "cp",
            &mvt("reprise", 4_000, None),
            t(7, 14),
        )
        .await
        .unwrap();
    assert_eq!(r.solde_milli, 5_000);
    // Type non déclaré ou salarié inconnu.
    invalide(
        ent.rh_mouvement_compteur_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            "cet",
            &mvt("acquisition", 1_000, None),
            t(7, 14),
        )
        .await,
    );
    assert!(ent
        .rh_mouvement_compteur_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            "cp",
            &mvt("acquisition", 1_000, None),
            t(7, 14),
        )
        .await
        .is_err());
    // Heures annualisées : le solde peut être négatif (heures dues).
    let r = ent
        .rh_mouvement_compteur_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            "heures_annualisees",
            &mvt("prise", 7_000, None),
            t(7, 15),
        )
        .await
        .unwrap();
    assert_eq!(r.solde_milli, -7_000);
    let l = ent.rh_soldes_a(c.etab, c.gest, SEC, s.id).await.unwrap();
    assert_eq!(solde(&l, "cp"), 5_000);
    assert_eq!(solde(&l, "heures_annualisees"), -7_000);
    // Lecture : sans droit, refus ; salarié inconnu, introuvable.
    interdit(
        ent.rh_soldes_a(c.etab, cast.prof.user_id, "enseignant", s.id)
            .await,
    );
    assert!(ent
        .rh_soldes_a(c.etab, c.gest, SEC, Uuid::new_v4())
        .await
        .is_err());
    // Ajout seul : ni modification ni suppression d'un mouvement.
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_rh_compteur_mvt SET quantite_milli = 1 WHERE salarie_id = $1")
            .bind(s.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_rh_compteur_mvt WHERE salarie_id = $1")
            .bind(s.id)
            .execute(pool)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn mes_soldes_et_journal() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    ent.rh_mouvement_compteur_a(
        c.etab,
        c.gest,
        SEC,
        s.id,
        "cp",
        &mvt("acquisition", 2_083, None),
        t(7, 10),
    )
    .await
    .unwrap();
    // Le salarié lit ses soldes sans identifiant ; un compte sans dossier de salarié : rien.
    let m = ent
        .rh_mes_soldes_a(c.etab, cast.prof.user_id)
        .await
        .unwrap();
    assert_eq!(solde(&m, "cp"), 2_083);
    assert!(ent
        .rh_mes_soldes_a(c.etab, cast.compta.user_id)
        .await
        .is_err());
    assert!(ent
        .rh_mes_soldes_a(Uuid::new_v4(), cast.prof.user_id)
        .await
        .is_err());
    // Le journal porte le geste et le code du compteur, jamais la quantité.
    let (n, detail): (i64, Option<String>) = sqlx::query_as(
        "SELECT count(*), max(detail) FROM ent_rh_journal WHERE etablissement_id = $1 AND salarie_id = $2 \
            AND action = 'compteur_mouvement'",
    )
    .bind(c.etab)
    .bind(s.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
    assert_eq!(detail.as_deref(), Some("cp"));
}

#[tokio::test]
async fn regime_de_temps() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    let reg = |du: NaiveDate, annualise: bool, h: Option<i64>| DefinirRegimeBody {
        du,
        annualise,
        heures_annuelles_milli: h,
    };
    // Contrat non signé : refus.
    invalide(
        ent.rh_definir_regime_temps_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &reg(jour(9, 1), false, None),
            t(7, 10),
        )
        .await,
    );
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    // Droit.
    interdit(
        ent.rh_definir_regime_temps_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &reg(jour(9, 1), false, None),
            t(7, 11),
        )
        .await,
    );
    // Cohérence annualisé / heures ; bornes ; début avant le contrat.
    for b in [
        reg(jour(9, 1), true, None),
        reg(jour(9, 1), false, Some(1_607_000)),
        reg(jour(9, 1), true, Some(0)),
        reg(jour(9, 1), true, Some(4_000_000)),
        reg(jour(8, 31), false, None),
    ] {
        invalide(
            ent.rh_definir_regime_temps_a(c.etab, c.gest, SEC, k.id, &b, t(7, 11))
                .await,
        );
    }
    let r1 = ent
        .rh_definir_regime_temps_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &reg(jour(9, 1), false, None),
            t(7, 11),
        )
        .await
        .unwrap();
    assert!(!r1.annualise && r1.au.is_none());
    // Nouveau régime au 1er janvier : le précédent est clos la veille.
    let r2 = ent
        .rh_definir_regime_temps_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &reg(jour(10, 1), true, Some(1_607_000)),
            t(7, 12),
        )
        .await
        .unwrap();
    assert_eq!(r2.heures_annuelles_milli, Some(1_607_000));
    let l = ent
        .rh_regimes_temps_a(c.etab, c.gest, SEC, k.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].au, Some(jour(9, 30)));
    assert_eq!(l[1].au, None);
    // Un régime commençant avant le dernier (période déjà couverte) : conflit.
    en_conflit(
        ent.rh_definir_regime_temps_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &reg(jour(9, 15), false, None),
            t(7, 13),
        )
        .await,
    );
    // Lecture sans droit : refus.
    interdit(
        ent.rh_regimes_temps_a(c.etab, cast.prof.user_id, "enseignant", k.id)
            .await,
    );
}
