//! Socle 49 (paie), lot RH19b : journal de paie et taxe sur les salaires (feature `labo`). Le barème est testé dans
//! `ent-paie::taxes` ; ici les droits, les bornes et les refus.
//!
//! | Règle | Test |
//! |---|---|
//! | journal : droit, calcul inconnu = introuvable | `journal_refus` |
//! | taxe : droit, bornes, employeur inconnu, valeurs non saisies ou non validées = conflit | `taxe_salaires_refus` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use ent_types::paie_rh19b::*;
use uuid::Uuid;

#[tokio::test]
async fn journal_refus() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    // Le droit de consultation seul (direction) ne donne pas le journal : il rend l'impôt et le net (R-RH58).
    donner(&ent, c.etab, c.gest, &["paie.bulletins.lire"]).await;
    interdit(
        ent.paie_journal_a(c.etab, c.gest, SEC, Uuid::new_v4())
            .await,
    );
    donner(&ent, c.etab, c.gest, &["paie.calculer"]).await;
    interdit(
        ent.paie_journal_a(c.etab, c.valid, COMPTA, Uuid::new_v4())
            .await,
    );
    assert!(matches!(
        ent.paie_journal_a(c.etab, c.gest, SEC, Uuid::new_v4())
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
}

#[tokio::test]
async fn taxe_salaires_refus() {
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
    let corps = |annee: i32, coef: i64| CalculerTaxeSalairesBody {
        annee,
        coefficient_pm: coef,
    };
    interdit(
        ent.paie_taxe_salaires_a(
            c.etab,
            c.valid,
            COMPTA,
            c.employeur,
            &corps(2026, 1_000_000),
            t(7, 9),
        )
        .await,
    );
    interdit(
        ent.paie_taxes_salaires_a(c.etab, c.valid, COMPTA, c.employeur)
            .await,
    );
    invalide(
        ent.paie_taxe_salaires_a(
            c.etab,
            c.gest,
            SEC,
            c.employeur,
            &corps(1999, 1_000_000),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.paie_taxe_salaires_a(
            c.etab,
            c.gest,
            SEC,
            c.employeur,
            &corps(2026, 2_000_000),
            t(7, 9),
        )
        .await,
    );
    assert!(matches!(
        ent.paie_taxe_salaires_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &corps(2026, 1_000_000),
            t(7, 9)
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // Seuils et abattement ne sont pas déposés : le calcul refuse tant qu'ils ne sont pas saisis et validés.
    en_conflit(
        ent.paie_taxe_salaires_a(
            c.etab,
            c.gest,
            SEC,
            c.employeur,
            &corps(2026, 1_000_000),
            t(7, 9),
        )
        .await,
    );
    assert!(ent
        .paie_taxes_salaires_a(c.etab, c.gest, SEC, c.employeur)
        .await
        .unwrap()
        .is_empty());
}

/// Les réductions entrent dans les totaux des bulletins des deux côtés : pas de fausse alerte ; un vrai écart reste signalé.
#[test]
fn concordance_avec_reductions() {
    use crate::paie_rh19b::controles_concordance;
    let l = |r: &str, n: &str, sal: i64, pat: i64| (r.to_string(), n.to_string(), sal, pat);
    let lignes = vec![
        l("salaire_base", "gain", 200_000, 0),
        l("vieillesse", "cotisation", 14_000, 17_000),
        l("reduction_hs", "reduction", -1_000, -500),
    ];
    assert!(controles_concordance(&lignes, 13_000, 16_500).is_empty());
    assert_eq!(controles_concordance(&lignes, 14_000, 16_500).len(), 1);
    assert_eq!(controles_concordance(&lignes, 13_000, 17_000).len(), 1);
}
