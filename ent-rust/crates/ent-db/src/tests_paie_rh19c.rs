//! Socle 49 (paie), lot RH19c : schéma des comptes et écritures en brouillard (feature `labo`). Le calcul des écritures est testé dans
//! `ent-paie::ecritures` ; ici les droits, les bornes et les refus.
//!
//! | Règle | Test |
//! |---|---|
//! | schéma : lecture avec `paie.bulletins.lire`, choix avec `comptabilite.parametrer`, rôle et numéro bornés, valeurs par défaut | `schema_comptable` |
//! | écritures : droits, objet inconnu = introuvable | `ecritures_refus` |
//! | plan : comptes de paie présents à la création de l'entité ; tiers agrégé réutilisé sur 421, absent sur 641 | `plan_et_tiers_agrege` |

use super::*;
use crate::comptabilite::entite_id;
use crate::paie_rh19c::tiers_agrege;
use crate::tenant_tx::TenantTx;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use ent_paie as paie;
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
    // La consultation seule ne donne pas le journal (impôt et net de tous).
    interdit(ent.paie_ecriture_journal_apercu_a(c.etab, c.gest, SEC, Uuid::new_v4()).await);
    donner(&ent, c.etab, c.gest, &["paie.calculer"]).await;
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

#[tokio::test]
async fn plan_et_tiers_agrege() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["comptabilite.parametrer"]).await;
    let corps = ent_types::comptabilite::CreerEntiteBody {
        raison_sociale: "OGEC".into(),
        siren: None,
        regime: None,
        seuil_double_validation_centimes: None,
    };
    ent.cg_creer_entite_a(c.etab, c.gest, SEC, &corps, t(7, 9))
        .await
        .unwrap();
    let mut tx = TenantTx::begin(ent.pool(), c.etab).await.unwrap();
    let entite = entite_id(&mut tx, c.etab).await.unwrap();
    for (_, compte, _) in paie::ecritures::ROLES {
        let (_, actif, _) = crate::comptabilite::compte_par_numero(&mut tx, c.etab, entite, compte)
            .await
            .unwrap_or_else(|_| panic!("compte {compte} absent du plan"));
        assert!(actif);
    }
    let a = tiers_agrege(&mut tx, c.etab, entite, "421000", t(7, 9))
        .await
        .unwrap();
    assert!(a.is_some());
    assert_eq!(
        a,
        tiers_agrege(&mut tx, c.etab, entite, "421000", t(7, 9))
            .await
            .unwrap()
    );
    assert_eq!(
        tiers_agrege(&mut tx, c.etab, entite, "641000", t(7, 9))
            .await
            .unwrap(),
        None
    );
    tx.commit().await.unwrap();
}
