//! Factures fournisseurs rattachées à une sortie (migration 8693) : droits, total, imputation analytique « séjour » au bon à payer.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_comptabilite_achats::{corps_facture, d_, lf, nouveau_fournisseur, vider_achats};
use crate::tests_paie_rh1::{donner, t, COMPTA, SEC};
use crate::tests_voyages_v2a::suivi;
use crate::voyages_factures::RattachementFacture;
use ent_types::comptabilite::*;
use ent_types::comptabilite_achats::*;

#[tokio::test(flavor = "multi_thread")]
async fn factures_rattachees_et_imputees_au_sejour() {
    let Some(x) = suivi().await else { return };
    let (ent, etab, sec, compta) = (&x.c.ent, x.c.etab, x.c.sec, x.c.compta);
    vider_achats(ent, etab).await;
    donner(ent, etab, sec, &["fournisseurs.gerer", "comptabilite.parametrer", "comptabilite.saisir", "comptabilite.valider", "factures_fournisseurs.deposer", "factures_fournisseurs.gerer"]).await;
    donner(ent, etab, compta, &["factures_fournisseurs.valider", "comptabilite.lire"]).await;
    let entite = CreerEntiteBody { raison_sociale: "OGEC de test".into(), siren: Some("123456789".into()), regime: None, seuil_double_validation_centimes: Some(5_000_000) };
    ent.cg_creer_entite_a(etab, sec, SEC, &entite, t(9, 9)).await.unwrap();
    ent.cg_ouvrir_exercice_a(etab, sec, SEC, &OuvrirExerciceBody { du: d_(2026, 9, 1), au: d_(2027, 8, 31) }, t(9, 9)).await.unwrap();
    let f = ent.cg_creer_fournisseur_a(etab, sec, SEC, &nouveau_fournisseur("Autocars du Val", None), t(10, 9)).await.unwrap().fournisseur;
    let depot = corps_facture(f.id, "CAR-12", vec![lf("Autocar aller et retour", 1, 90_000, Some("606400"), None)]);
    let facture = ent.cg_deposer_facture_a(etab, sec, SEC, &depot, t(12, 9)).await.unwrap().facture;

    // Le porteur et une famille ne voient ni ne rattachent rien.
    let saisie = || RattachementFacture { facture_id: facture.id };
    assert!(ent.voyage_factures(&x.porteur(), x.s.id).await.is_err());
    assert!(ent.voyage_factures(&x.parent(x.parent_a), x.s.id).await.is_err());
    assert!(ent.voyage_facture_rattacher(&x.porteur(), x.s.id, saisie()).await.is_err());

    let libres = ent.voyage_factures(&x.compta(), x.s.id).await.unwrap();
    assert!(libres.rattachees.is_empty() && libres.disponibles.iter().any(|l| l.id == facture.id));
    let v = ent.voyage_facture_rattacher(&x.compta(), x.s.id, saisie()).await.unwrap();
    assert_eq!(v.total_centimes, facture.total_ttc_centimes);
    assert!(!v.rattachees[0].imputee && v.disponibles.iter().all(|l| l.id != facture.id));
    assert!(ent.voyage_facture_rattacher(&x.compta(), x.s.id, saisie()).await.is_err(), "une seule fois");
    // Retrait possible tant que rien n'est imputé, puis nouveau rattachement.
    assert!(ent.voyage_facture_retirer(&x.compta(), x.s.id, facture.id).await.unwrap().rattachees.is_empty());
    ent.voyage_facture_rattacher(&x.compta(), x.s.id, saisie()).await.unwrap();

    // Au bon à payer, la charge est imputée à la section « séjour » de la sortie : plus de retrait.
    if facture.etat == "a_rapprocher" {
        ent.cg_accepter_ecart_a(etab, sec, SEC, facture.id, &DecisionDemandeBody { motif: Some("Hors commande, accord de la direction".into()) }, t(12, 10)).await.unwrap();
    }
    ent.cg_bon_a_payer_a(etab, compta, COMPTA, facture.id, t(12, 11)).await.unwrap();
    let v = ent.voyage_factures(&x.compta(), x.s.id).await.unwrap();
    assert!(v.rattachees[0].imputee, "{:?}", v.rattachees);
    assert!(ent.voyage_facture_retirer(&x.compta(), x.s.id, facture.id).await.is_err());

    // Une facture dont l'écriture est déjà validée (au bon à payer, avant tout rattachement) se reclasse par une opération diverse, proposée puis confirmée.
    let depot = corps_facture(f.id, "CAR-13", vec![lf("Autocar, supplément", 1, 12_000, Some("606400"), None)]);
    let tard = ent.cg_deposer_facture_a(etab, sec, SEC, &depot, t(12, 12)).await.unwrap().facture;
    if tard.etat == "a_rapprocher" {
        ent.cg_accepter_ecart_a(etab, sec, SEC, tard.id, &DecisionDemandeBody { motif: Some("Hors commande, accord de la direction".into()) }, t(12, 13)).await.unwrap();
    }
    ent.cg_bon_a_payer_a(etab, compta, COMPTA, tard.id, t(12, 14)).await.unwrap();
    let v = ent.voyage_facture_rattacher(&x.compta(), x.s.id, RattachementFacture { facture_id: tard.id }).await.unwrap();
    let l = v.rattachees.iter().find(|l| l.id == tard.id).unwrap();
    assert!(l.reclassable && !l.imputee && !l.reclassee, "{l:?}");

    let jour = d_(2026, 10, 12);
    assert!(ent.voyage_facture_reclasser(&x.porteur(), x.s.id, tard.id, false, jour).await.is_err());
    let prevu = ent.voyage_facture_reclasser(&x.compta(), x.s.id, tard.id, false, jour).await;
    // La comptabilité de ce jeu de droits lit et valide ; la saisie appartient au secrétariat.
    assert!(prevu.is_err());
    donner(ent, etab, compta, &["factures_fournisseurs.valider", "comptabilite.lire", "comptabilite.saisir"]).await;
    let prevu = ent.voyage_facture_reclasser(&x.compta(), x.s.id, tard.id, false, jour).await.unwrap();
    assert!(prevu.ecriture_id.is_none());
    assert_eq!(prevu.lignes.iter().map(|l| l.montant_centimes).sum::<i64>(), tard.total_ttc_centimes);
    let fait = ent.voyage_facture_reclasser(&x.compta(), x.s.id, tard.id, true, jour).await.unwrap();
    assert!(fait.ecriture_id.is_some());
    assert!(ent.voyage_facture_reclasser(&x.compta(), x.s.id, tard.id, true, jour).await.is_err(), "une seule fois");
    assert!(ent.voyage_facture_retirer(&x.compta(), x.s.id, tard.id).await.is_err(), "reclassée : l'écriture resterait au séjour");
    let v = ent.voyage_factures(&x.compta(), x.s.id).await.unwrap();
    let l = v.rattachees.iter().find(|l| l.id == tard.id).unwrap();
    assert!(l.reclassee && !l.reclassable, "{l:?}");

    // Le dossier comptable se dépose dans les documents de la sortie, pas pour le porteur sans droit d'argent.
    assert!(ent.voyage_dossier_comptable_deposer(&x.porteur(), x.s.id).await.is_err());
    let doc = ent.voyage_dossier_comptable_deposer(&x.compta(), x.s.id).await.unwrap();
    let docs = ent.voyage_documents(&x.compta(), x.s.id).await.unwrap();
    assert!(docs.iter().any(|d| d.id == doc && d.type_ == "dossier_comptable"));

    // La nature de demande se choisit dans la liste de l'établissement, réglée par la direction.
    let n = ent.voyage_nature_demande(&x.porteur(), x.s.id).await.unwrap();
    assert!(n.nature.is_none() && n.peut_choisir && !n.peut_regler && !n.choix.is_empty());
    assert!(ent.voyage_nature_demande_choisir(&x.porteur(), x.s.id, Some("Inventée".into())).await.is_err());
    ent.voyage_nature_demande_choisir(&x.porteur(), x.s.id, Some(n.choix[0].clone())).await.unwrap();
    assert_eq!(ent.voyage_nature_demande(&x.porteur(), x.s.id).await.unwrap().nature, Some(n.choix[0].clone()));
    assert!(ent.voyages_natures_regler(&x.porteur(), vec!["Classe de neige".into()]).await.is_err());
}

