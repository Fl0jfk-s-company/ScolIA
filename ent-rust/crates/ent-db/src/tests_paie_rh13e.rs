//! Socle 49 (paie), lot RH13e : annualisation et régularisation (feature `labo`). Le moteur pur est testé dans
//! `ent-paie::annualisation` ; ici les droits, les bornes et les refus.
//!
//! | Règle | Test |
//! |---|---|
//! | période : droit, bornes, pas de chevauchement, annulation une seule fois ; régularisation refusée avant la fin de période | `annualisation_periodes` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::paie_rh13e::*;
use uuid::Uuid;

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

#[tokio::test]
async fn annualisation_periodes() {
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
    let corps = |du: NaiveDate, au: NaiveDate| DeclarerAnnualisationBody { du, au };
    interdit(
        ent.paie_annualisation_declarer_a(
            c.etab,
            c.valid,
            COMPTA,
            s.id,
            &corps(jour(2026, 9, 1), jour(2027, 8, 31)),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.paie_annualisation_declarer_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(2026, 9, 1), jour(2028, 8, 31)),
            t(7, 9),
        )
        .await,
    );
    assert!(matches!(
        ent.paie_annualisation_declarer_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &corps(jour(2026, 9, 1), jour(2027, 8, 31)),
            t(7, 9)
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    let a = ent
        .paie_annualisation_declarer_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(2026, 9, 1), jour(2027, 8, 31)),
            t(7, 9),
        )
        .await
        .unwrap();
    en_conflit(
        ent.paie_annualisation_declarer_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(jour(2027, 8, 1), jour(2027, 12, 31)),
            t(7, 9),
        )
        .await,
    );
    // La période se termine en 2027 : la régularisation est refusée tant qu'elle n'est pas terminée.
    en_conflit(
        ent.paie_regularisation_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            &CalculerRegularisationBody {
                heures_effectuees_centiemes: 160_000,
            },
            t(7, 10),
        )
        .await,
    );
    interdit(
        ent.paie_annualisation_annuler_a(c.etab, c.valid, COMPTA, a.id, t(7, 10))
            .await,
    );
    assert!(
        ent.paie_annualisation_annuler_a(c.etab, c.gest, SEC, a.id, t(7, 10))
            .await
            .unwrap()
            .annule
    );
    en_conflit(
        ent.paie_annualisation_annuler_a(c.etab, c.gest, SEC, a.id, t(7, 11))
            .await,
    );
    assert_eq!(
        ent.paie_annualisations_a(c.etab, c.gest, SEC, s.id)
            .await
            .unwrap()
            .len(),
        1
    );
}

/// Douze mois pleins : le dû annuel ; sinon au prorata des jours de la période.
#[test]
fn heures_dues_au_prorata_de_la_periode() {
    use crate::paie_rh13e::proratiser_periode;
    assert_eq!(
        proratiser_periode(160_700, jour(2026, 9, 1), jour(2027, 8, 31)),
        160_700
    );
    // Année comprenant un 29 février : toujours le dû annuel.
    assert_eq!(
        proratiser_periode(160_700, jour(2027, 9, 1), jour(2028, 8, 31)),
        160_700
    );
    // Du 1er janvier au 30 juin 2026 : 181 jours.
    assert_eq!(
        proratiser_periode(160_700, jour(2026, 1, 1), jour(2026, 6, 30)),
        79_690
    );
}
