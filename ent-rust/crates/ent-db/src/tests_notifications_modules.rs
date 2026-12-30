//! Branchement des notifications des modules récents (compta, paiements, examens, post-bac, CDI) : lectures valides contre le schéma
//! migré, porteurs d'un droit calculés. Les parcours complets sont dans les tests de chaque module (`tests_comptabilite_achats`,
//! `tests_finances`, `tests_cdi_bib2`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use crate::afaire_sources::taches_ouvertes_sql;
use crate::notif_modules;
use crate::tenant_tx::TenantTx;
use crate::tests_evaluations::labo;
use crate::tests_paie_rh1::donner;
use chrono::Utc;
use ent_auth::Action;
use uuid::Uuid;

/// Sans fait, aucun avis ; chaque lecture du lot est valide contre le schéma réel (colonnes, types) ; le rapprochement de l'à-faire
/// (qui lit toutes les natures dérivées, dont les cinq nouvelles) passe.
#[tokio::test]
async fn les_lectures_des_modules_sont_valides_et_sans_fait_aucun_avis() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let inconnu = Uuid::new_v4();
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    assert_eq!(
        notif_modules::convocations_epreuve(&mut tx, etab, inconnu, None)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        notif_modules::annulation_epreuve(&mut tx, etab, inconnu)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        notif_modules::colloscope_publie(&mut tx, etab, inconnu)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        notif_modules::colle_reportee(&mut tx, etab, inconnu, inconnu, Utc::now(), None)
            .await
            .unwrap(),
        0
    );
    assert!(notif_modules::comptes_convoques(&mut tx, etab, inconnu)
        .await
        .unwrap()
        .is_empty());
    assert!(
        notif_modules::comptes_trinome(&mut tx, etab, inconnu, Utc::now())
            .await
            .unwrap()
            .is_empty()
    );
    assert!(notif_modules::compte_de_agent(&mut tx, etab, inconnu)
        .await
        .unwrap()
        .is_none());
    for code in [
        "compta.bap_comptable",
        "compta.bap_direction",
        "fin.regler_rejet",
        "fin.tache_facturation",
        "fin.relances_a_valider",
        "fin.brouillons_a_emettre",
        "cdi.rendre_pret",
        "postbac.colle_a_noter",
    ] {
        let s = taches_ouvertes_sql(&mut tx, etab, code, Some(&[inconnu]))
            .await
            .unwrap_or_else(|e| panic!("{code} : {e:?}"));
        assert!(s.is_empty(), "{code}");
        taches_ouvertes_sql(&mut tx, etab, code, None)
            .await
            .unwrap_or_else(|e| panic!("{code} : {e:?}"));
    }
    tx.commit().await.unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    ent.cdi_relances_retard_au(etab, jour).await.unwrap();
    let rapport = ent.rapprocher_afaire(etab, Utc::now()).await.unwrap();
    for code in [
        "compta.bap_comptable",
        "compta.bap_direction",
        "fin.regler_rejet",
        "fin.tache_facturation",
        "fin.relances_a_valider",
        "fin.brouillons_a_emettre",
        "cdi.rendre_pret",
        "postbac.colle_a_noter",
    ] {
        assert!(
            rapport.natures.iter().any(|n| n.nature == code),
            "{code} lue par le rapprochement"
        );
    }
}

/// Les porteurs d'un droit sont calculés (droits effectifs), jamais saisis : ni la famille, ni un personnel sans le droit.
#[tokio::test]
async fn les_porteurs_d_un_droit_sont_calcules_depuis_les_droits_effectifs() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    donner(
        &ent,
        etab,
        cast.compta.user_id,
        &["factures_fournisseurs.valider"],
    )
    .await;
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    let valideurs = ent
        .porteurs_du_droit_conn(&mut tx, etab, Action::FacturesFournisseursValider)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(valideurs.contains(&cast.compta.user_id));
    assert!(
        !valideurs.contains(&cast.parent_lea.user_id),
        "jamais la famille"
    );
    assert!(
        !valideurs.contains(&cast.prof.user_id),
        "jamais un personnel sans le droit"
    );
}
