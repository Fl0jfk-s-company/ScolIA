//! Socle 49 (paie), lot RH19c : schéma des comptes et écritures en brouillard (feature `labo`). Le calcul des écritures est testé dans
//! `ent-paie::ecritures` ; ici les droits, les bornes et les refus.
//!
//! | Règle | Test |
//! |---|---|
//! | schéma : lecture avec `paie.bulletins.lire`, choix avec `comptabilite.parametrer`, rôle et numéro bornés, valeurs par défaut | `schema_comptable` |
//! | écritures : droits, objet inconnu = introuvable | `ecritures_refus` |
//! | provision : variation contre la dernière TRANSMISE ; une antérieure est refusée | `provision_contre_la_derniere_transmise` |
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
    interdit(
        ent.paie_ecriture_journal_apercu_a(c.etab, c.gest, SEC, Uuid::new_v4())
            .await,
    );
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

#[tokio::test]
async fn provision_contre_la_derniere_transmise() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &[
            "paie.bulletins.lire",
            "paie.valider",
            "comptabilite.parametrer",
            "comptabilite.saisir",
        ],
    )
    .await;
    let corps = ent_types::comptabilite::CreerEntiteBody {
        raison_sociale: "OGEC".into(),
        siren: None,
        regime: None,
        seuil_double_validation_centimes: None,
    };
    ent.cg_creer_entite_a(c.etab, c.gest, SEC, &corps, t(7, 9))
        .await
        .unwrap();
    let jour = |m: u32, d: u32| chrono::NaiveDate::from_ymd_opt(2026, m, d).unwrap();
    ent.cg_ouvrir_exercice_a(
        c.etab,
        c.gest,
        SEC,
        &ent_types::comptabilite::OuvrirExerciceBody {
            du: jour(9, 1),
            au: chrono::NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
        },
        t(7, 9),
    )
    .await
    .unwrap();
    let mut ids = Vec::new();
    for (au, indemnites) in [
        (jour(9, 30), 80_000i64),
        (jour(10, 31), 100_000),
        (jour(11, 15), 130_000),
        (jour(11, 30), 150_000),
    ] {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_paie_provision_cp (id, etablissement_id, employeur_id, au, nb_salaries, jours_milli, \
             indemnites_centimes, taux_charges_pm, charges_centimes, calcule_par, calcule_le) \
             VALUES ($1, $2, $3, $4, 1, 1000, $5, 0, 0, $6, $7)",
        )
        .bind(id)
        .bind(c.etab)
        .bind(c.employeur)
        .bind(au)
        .bind(indemnites)
        .bind(c.gest)
        .bind(t(7, 9))
        .execute(ent.pool_verif())
        .await
        .unwrap();
        ids.push(id);
    }
    ent.paie_ecriture_provision_transmettre_a(c.etab, c.gest, SEC, ids[1], t(7, 10))
        .await
        .unwrap();
    // Le calcul du 15 novembre n'est pas transmis : la variation du 30 se prend contre le 31 octobre.
    let a = ent
        .paie_ecriture_provision_apercu_a(c.etab, c.gest, SEC, ids[3])
        .await
        .unwrap();
    assert_eq!(
        a.lignes.iter().map(|l| l.debit_centimes).sum::<i64>(),
        50_000
    );
    // Antérieure à la dernière transmise : refusée.
    en_conflit(
        ent.paie_ecriture_provision_apercu_a(c.etab, c.gest, SEC, ids[0])
            .await,
    );
    en_conflit(
        ent.paie_ecriture_provision_transmettre_a(c.etab, c.gest, SEC, ids[0], t(7, 11))
            .await,
    );
    ent.paie_ecriture_provision_transmettre_a(c.etab, c.gest, SEC, ids[3], t(7, 12))
        .await
        .unwrap();
    // La première transmise reste consultable avec sa propre variation.
    let a = ent
        .paie_ecriture_provision_apercu_a(c.etab, c.gest, SEC, ids[1])
        .await
        .unwrap();
    assert_eq!(
        a.lignes.iter().map(|l| l.debit_centimes).sum::<i64>(),
        100_000
    );
}
