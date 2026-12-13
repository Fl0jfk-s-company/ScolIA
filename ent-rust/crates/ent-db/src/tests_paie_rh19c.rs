//! Socle 49 (paie), lot RH19c : schéma des comptes et écritures en brouillard (feature `labo`). Le calcul des écritures est testé dans
//! `ent-paie::ecritures` ; ici les droits, les bornes et les refus.
//!
//! | Règle | Test |
//! |---|---|
//! | schéma : lecture avec `paie.bulletins.lire`, choix avec `comptabilite.parametrer`, rôle et numéro bornés, valeurs par défaut | `schema_comptable` |
//! | écritures : droits, objet inconnu = introuvable | `ecritures_refus` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use ent_types::paie_rh19c::*;
use uuid::Uuid;

#[tokio::test]
async fn schema_comptable() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &["paie.bulletins.lire", "comptabilite.parametrer"],
    )
    .await;
    interdit(ent.paie_schema_comptable_a(c.etab, c.valid, COMPTA).await);
    let l = ent
        .paie_schema_comptable_a(c.etab, c.gest, SEC)
        .await
        .unwrap();
    assert!(l.iter().all(|x| x.par_defaut));
    assert_eq!(
        l.iter()
            .find(|x| x.role == "charge_remuneration")
            .unwrap()
            .compte_numero,
        "641000"
    );
    let corps = |n: &str| DefinirCompteBody {
        compte_numero: n.into(),
    };
    interdit(
        ent.paie_definir_compte_a(
            c.etab,
            c.valid,
            COMPTA,
            "dette_net",
            &corps("421100"),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.paie_definir_compte_a(c.etab, c.gest, SEC, "inconnu", &corps("421100"), t(7, 9))
            .await,
    );
    invalide(
        ent.paie_definir_compte_a(c.etab, c.gest, SEC, "dette_net", &corps("42x"), t(7, 9))
            .await,
    );
    let d = ent
        .paie_definir_compte_a(c.etab, c.gest, SEC, "dette_net", &corps("421100"), t(7, 9))
        .await
        .unwrap();
    assert!(!d.par_defaut);
    let l = ent
        .paie_schema_comptable_a(c.etab, c.gest, SEC)
        .await
        .unwrap();
    let net = l.iter().find(|x| x.role == "dette_net").unwrap();
    assert_eq!(
        (net.compte_numero.as_str(), net.par_defaut),
        ("421100", false)
    );
}

#[tokio::test]
async fn ecritures_refus() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["paie.bulletins.lire"]).await;
    interdit(
        ent.paie_ecriture_journal_apercu_a(c.etab, c.valid, COMPTA, Uuid::new_v4())
            .await,
    );
    assert!(matches!(
        ent.paie_ecriture_journal_apercu_a(c.etab, c.gest, SEC, Uuid::new_v4())
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert!(matches!(
        ent.paie_ecriture_provision_apercu_a(c.etab, c.gest, SEC, Uuid::new_v4())
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // Transmettre exige `paie.valider`, que ce compte n'a pas.
    interdit(
        ent.paie_ecriture_journal_transmettre_a(c.etab, c.gest, SEC, Uuid::new_v4(), t(7, 9))
            .await,
    );
    interdit(
        ent.paie_ecriture_provision_transmettre_a(c.etab, c.gest, SEC, Uuid::new_v4(), t(7, 9))
            .await,
    );
}
