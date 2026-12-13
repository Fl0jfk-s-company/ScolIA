//! Socle 49 (paie), lot RH13a : relevés d'IJSS, règles des absences (feature `labo`). Le moteur pur (retenue par méthode, maintien
//! légal) est testé dans `ent-paie::absences` ; les règles d'absence et leur effet sur le calcul le sont dans `tests_paie_rh12c`.
//!
//! | Règle | Test |
//! |---|---|
//! | arrêt déclaré : droit, bornes, pas de chevauchement, annulation une seule fois, libre ensuite | `arrets_declares` |
//! | relevé d'IJSS : droit, bornes, pas de chevauchement, rapprochement une seule fois, subrogation seulement | `releves_d_ijss` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::paie_rh13a::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

#[tokio::test]
async fn releves_d_ijss() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &["paie.calculer", "paie.bulletins.lire"],
    )
    .await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
    let corps = |du: NaiveDate, au: NaiveDate, montant: i64, subrogation: bool| SaisirIjssBody {
        du,
        au,
        montant_centimes: montant,
        subrogation,
    };
    interdit(
        ent.paie_ijss_saisir_a(
            c.etab,
            c.valid,
            COMPTA,
            s.id,
            &corps(jour(12, 1), jour(12, 5), 10_000, true),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.paie_ijss_saisir_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(12, 5), jour(12, 1), 10_000, true),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.paie_ijss_saisir_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(12, 1), jour(12, 5), 0, true),
            t(7, 9),
        )
        .await,
    );
    assert!(matches!(
        ent.paie_ijss_saisir_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &corps(jour(12, 1), jour(12, 5), 10_000, true),
            t(7, 9)
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    let a = ent
        .paie_ijss_saisir_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(12, 1), jour(12, 4), 20_000, true),
            t(7, 9),
        )
        .await
        .unwrap();
    en_conflit(
        ent.paie_ijss_saisir_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(12, 4), jour(12, 6), 5_000, false),
            t(7, 9),
        )
        .await,
    );
    let b = ent
        .paie_ijss_saisir_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(12, 5), jour(12, 6), 5_000, false),
            t(7, 9),
        )
        .await
        .unwrap();
    // Rapprochement : seulement un relevé subrogé, une seule fois, jamais avant le début ni dans le futur.
    en_conflit(
        ent.paie_ijss_percue_a(
            c.etab,
            c.gest,
            SEC,
            b.id,
            &IjssPercueBody { le: jour(12, 6) },
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.paie_ijss_percue_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            &IjssPercueBody { le: jour(12, 30) },
            t(7, 10),
        )
        .await,
    );
    let p = ent
        .paie_ijss_percue_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            &IjssPercueBody { le: jour(12, 6) },
            t(7, 10),
        )
        .await
        .unwrap();
    assert_eq!(p.percue_le, Some(jour(12, 6)));
    en_conflit(
        ent.paie_ijss_percue_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            &IjssPercueBody { le: jour(12, 6) },
            t(7, 11),
        )
        .await,
    );
    let l = ent.paie_ijss_a(c.etab, c.gest, SEC, s.id).await.unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].id, b.id, "le plus récent d'abord");
    interdit(ent.paie_ijss_a(c.etab, c.valid, COMPTA, s.id).await);
    // Jamais pour sa propre paie : le salarié est le compte du professeur.
    donner(
        &ent,
        c.etab,
        cast.prof.user_id,
        &["paie.calculer", "paie.bulletins.lire"],
    )
    .await;
    interdit(
        ent.paie_ijss_saisir_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            s.id,
            &corps(jour(12, 10), jour(12, 11), 1_000, false),
            t(7, 12),
        )
        .await,
    );
}

#[tokio::test]
async fn arrets_declares() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &["paie.calculer", "paie.bulletins.lire"],
    )
    .await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
    let corps = |du: NaiveDate, au: NaiveDate| DeclarerArretBody {
        du,
        au,
        professionnel: false,
    };
    interdit(
        ent.paie_arret_declarer_a(
            c.etab,
            c.valid,
            COMPTA,
            s.id,
            &corps(jour(12, 1), jour(12, 9)),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.paie_arret_declarer_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(12, 9), jour(12, 1)),
            t(7, 9),
        )
        .await,
    );
    assert!(matches!(
        ent.paie_arret_declarer_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &corps(jour(12, 1), jour(12, 9)),
            t(7, 9)
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    let a = ent
        .paie_arret_declarer_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(12, 1), jour(12, 9)),
            t(7, 9),
        )
        .await
        .unwrap();
    assert!(!a.annule);
    en_conflit(
        ent.paie_arret_declarer_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(12, 9), jour(12, 12)),
            t(7, 9),
        )
        .await,
    );
    interdit(
        ent.paie_arret_annuler_a(c.etab, c.valid, COMPTA, a.id, t(7, 10))
            .await,
    );
    assert!(
        ent.paie_arret_annuler_a(c.etab, c.gest, SEC, a.id, t(7, 10))
            .await
            .unwrap()
            .annule
    );
    en_conflit(
        ent.paie_arret_annuler_a(c.etab, c.gest, SEC, a.id, t(7, 11))
            .await,
    );
    // L'arrêt annulé ne bloque plus une nouvelle déclaration sur la même période.
    ent.paie_arret_declarer_a(
        c.etab,
        c.gest,
        SEC,
        s.id,
        &corps(jour(12, 5), jour(12, 12)),
        t(7, 12),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.paie_arrets_a(c.etab, c.gest, SEC, s.id)
            .await
            .unwrap()
            .len(),
        2
    );
}
