//! Socle 49 (paie), lot RH13b : indemnité de congés payés et provision (feature `labo`). Le moteur pur est testé dans
//! `ent-paie::conges` ; ici les droits, les bornes et les refus.
//!
//! | Règle | Test |
//! |---|---|
//! | indemnité : droit `paie.calculer`, bornes, salarié inconnu, jamais sans bulletin validé | `indemnite_de_conges_refus` |
//! | provision : droit, bornes, date future, employeur inconnu, diviseur non validé = conflit | `provision_de_conges_refus` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::paie_rh13b::*;
use uuid::Uuid;

#[tokio::test]
async fn indemnite_de_conges_refus() {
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
    let corps = |annee: i32, jours: i64| CalculerIndemniteCongesBody {
        annee_reference: annee,
        jours_pris_milli: jours,
    };
    interdit(
        ent.paie_indemnite_conges_a(c.etab, c.valid, COMPTA, s.id, &corps(2025, 5000), t(7, 9))
            .await,
    );
    interdit(
        ent.paie_indemnites_conges_a(c.etab, c.valid, COMPTA, s.id)
            .await,
    );
    invalide(
        ent.paie_indemnite_conges_a(c.etab, c.gest, SEC, s.id, &corps(1999, 5000), t(7, 9))
            .await,
    );
    invalide(
        ent.paie_indemnite_conges_a(c.etab, c.gest, SEC, s.id, &corps(2025, 0), t(7, 9))
            .await,
    );
    assert!(matches!(
        ent.paie_indemnite_conges_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &corps(2025, 5000),
            t(7, 9)
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // Aucun bulletin validé sur la période : indemnité non calculable.
    en_conflit(
        ent.paie_indemnite_conges_a(c.etab, c.gest, SEC, s.id, &corps(2025, 5000), t(7, 9))
            .await,
    );
    assert!(ent
        .paie_indemnites_conges_a(c.etab, c.gest, SEC, s.id)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn provision_de_conges_refus() {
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
    let au = NaiveDate::from_ymd_opt(2026, 5, 31).unwrap();
    let corps = |au: NaiveDate, taux: i64| CalculerProvisionBody {
        au,
        taux_charges_pm: taux,
    };
    interdit(
        ent.paie_provision_conges_a(
            c.etab,
            c.valid,
            COMPTA,
            c.employeur,
            &corps(au, 450_000),
            t(7, 9),
        )
        .await,
    );
    interdit(
        ent.paie_provisions_conges_a(c.etab, c.valid, COMPTA, c.employeur)
            .await,
    );
    invalide(
        ent.paie_provision_conges_a(c.etab, c.gest, SEC, c.employeur, &corps(au, -1), t(7, 9))
            .await,
    );
    invalide(
        ent.paie_provision_conges_a(
            c.etab,
            c.gest,
            SEC,
            c.employeur,
            &corps(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(), 450_000),
            t(7, 9),
        )
        .await,
    );
    assert!(matches!(
        ent.paie_provision_conges_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &corps(au, 450_000),
            t(7, 9)
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // Le diviseur est déposé « saisi » : tant qu'une autre personne ne l'a pas validé, la provision n'est pas calculable.
    en_conflit(
        ent.paie_provision_conges_a(
            c.etab,
            c.gest,
            SEC,
            c.employeur,
            &corps(au, 450_000),
            t(7, 9),
        )
        .await,
    );
}
