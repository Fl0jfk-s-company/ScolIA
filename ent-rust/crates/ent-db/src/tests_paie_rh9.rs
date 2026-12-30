//! Socle 49 (paie), lot RH9 : collectif et rapports (feature `labo`). La base de test est partagée : les assertions portent sur les
//! invariants du secret statistique (R-RH25), jamais sur des effectifs exacts.
//!
//! | Règle | Test |
//! |---|---|
//! | aucune catégorie diffusée sous le seuil, total protégé, seuils « atteint ou non », droits | `rapport_effectifs_sous_secret` |
//! | masse salariale et comparaison masquées sous le seuil, comparaison journalisée | `masse_et_comparaison_sous_secret` |

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdd, cdi, droits_contrat, signature};
use chrono::NaiveDate;
use domain_eleve::pilotage::K_STANDARD;
use ent_types::paie_rh::*;

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

/// Un CDD (rarement plus de quelques-uns dans le labo) signé et rémunéré.
async fn un_cdd(ent: &crate::service::PgEnt, c: &Cadre, user: uuid::Uuid) {
    let agent = agent_de(ent, c.etab, user).await;
    let s = salarie(ent, c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &cdd(
                "accroissement_temporaire",
                jour(2026, 11, 2),
                Some(jour(2027, 6, 30)),
            ),
            t(7, 9),
        )
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(2026, 11, 2),
    )
    .await
    .unwrap();
    ent.rh_fixer_remuneration_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &FixerRemunerationBody {
            du: jour(2026, 11, 2),
            salaire_base_mensuel_centimes: 210_000,
            taux_horaire_centimes: None,
        },
        t(7, 11),
    )
    .await
    .unwrap();
}

fn invariants(l: &[CategorieEffectifDto]) {
    for c in l {
        assert_eq!(c.masque, c.effectif.is_none(), "{}", c.categorie);
        if let Some(n) = c.effectif {
            assert!(
                n == 0 || n >= K_STANDARD,
                "{} diffusée à {n} < k",
                c.categorie
            );
        }
    }
}

#[tokio::test]
async fn rapport_effectifs_sous_secret() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let au = jour(2026, 12, 12);
    interdit(
        ent.rh_rapport_effectifs_a(c.etab, c.gest, SEC, au, jour(2026, 1, 1))
            .await,
    );
    donner(&ent, c.etab, c.gest, &["rh.rapports"]).await;
    invalide(
        ent.rh_rapport_effectifs_a(c.etab, c.gest, SEC, au, jour(2020, 1, 1))
            .await,
    );
    invalide(
        ent.rh_rapport_effectifs_a(c.etab, c.gest, SEC, jour(2026, 1, 1), au)
            .await,
    );
    // Un CDD de plus : sa catégorie compte quelques personnes, jamais diffusées si elles sont moins de k.
    un_cdd(&ent, &c, cast.prof.user_id).await;
    let r = ent
        .rh_rapport_effectifs_a(c.etab, c.gest, SEC, au, jour(2026, 1, 1))
        .await
        .unwrap();
    invariants(&r.par_type_contrat);
    let cdd_masque = r
        .par_type_contrat
        .iter()
        .find(|x| x.categorie == "cdd")
        .unwrap();
    let eff: i64 = cdd_masque.effectif.unwrap_or(0);
    assert!(eff == 0 || eff >= K_STANDARD);
    // Un total n'est jamais diffusé s'il est sous le seuil, ni quand une catégorie masquée serait retrouvée par soustraction.
    if let Some(t) = r.total {
        assert!(t >= K_STANDARD);
        let masquees = r.par_type_contrat.iter().filter(|x| x.masque).count();
        assert!(
            masquees != 1,
            "une seule catégorie masquée se retrouverait par soustraction"
        );
    } else {
        assert!(r.total_masque);
    }
    // Les seuils ne disent que « atteint ou non ».
    assert_eq!(r.seuils.len(), 3);
    assert!(r.seuils.iter().all(|s| s.seuil == 11 || s.seuil == 50));
    for m in [r.entrees, r.sorties].into_iter().flatten() {
        assert!(m >= K_STANDARD, "mouvement diffusé sous le seuil");
    }
}

#[tokio::test]
async fn masse_et_comparaison_sous_secret() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let au = jour(2026, 12, 12);
    // Un CDI rémunéré (le droit de gestion des rémunérations est celui de la comptabilité de test).
    let agent = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(2026, 9, 1)), t(7, 9))
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(2026, 9, 1),
    )
    .await
    .unwrap();
    ent.rh_fixer_remuneration_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &FixerRemunerationBody {
            du: jour(2026, 9, 1),
            salaire_base_mensuel_centimes: 250_000,
            taux_horaire_centimes: None,
        },
        t(7, 11),
    )
    .await
    .unwrap();
    interdit(ent.rh_masse_salariale_a(c.etab, c.gest, SEC, au).await);
    interdit(
        ent.rh_comparer_remunerations_a(c.etab, c.gest, SEC, au, t(7, 12))
            .await,
    );
    donner(
        &ent,
        c.etab,
        c.gest,
        &["paie.lire_agrege", "paie.lire_remunerations"],
    )
    .await;
    let m = ent
        .rh_masse_salariale_a(c.etab, c.gest, SEC, au)
        .await
        .unwrap();
    for x in &m.categories {
        assert_eq!(x.masque, x.effectif.is_none());
        assert_eq!(
            x.masque,
            x.masse_base_centimes.is_none(),
            "{} : masse et effectif vont ensemble",
            x.categorie
        );
        if let Some(n) = x.effectif {
            assert!(n == 0 || n >= K_STANDARD);
        }
    }
    assert_eq!(m.total_masque, m.total_base_centimes.is_none());
    let avant: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND action = 'remunerations_comparees'")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let cmp = ent
        .rh_comparer_remunerations_a(c.etab, c.gest, SEC, au, t(7, 12))
        .await
        .unwrap();
    for x in &cmp {
        if x.masque {
            assert!(
                x.effectif.is_none()
                    && x.minimum_centimes.is_none()
                    && x.mediane_centimes.is_none()
                    && x.maximum_centimes.is_none()
            );
        }
        if let Some(n) = x.effectif {
            assert!(n >= K_STANDARD, "{} comparée à {n} < k", x.categorie);
            assert!(
                x.minimum_centimes <= x.mediane_centimes
                    && x.mediane_centimes <= x.maximum_centimes
            );
        }
    }
    let apres: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND action = 'remunerations_comparees'")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(apres, avant + 1, "la comparaison est journalisée");
}
