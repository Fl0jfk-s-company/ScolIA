//! Socle 25, lot P7 : remboursements, crédits manuels et lots de virements (migration 5510).
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use ent_auth::Role;
use ent_types::paiements_remboursements::*;
use uuid::Uuid;

const PARENT: &str = "parent";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |e| { e.install_mail_dry_run(); }).await)
}

fn credit(foyer: Uuid, montant: i64) -> ProposerCreditBody {
    ProposerCreditBody { foyer_id: foyer, motif_credit: "caution".into(), montant_centimes: montant, justification: "Caution restituée à la sortie".into() }
}

#[tokio::test]
async fn credit_manuel_justifie_cloisonne_par_foyer_et_choix_du_payeur_seul() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let compta = Role::Compta.as_str();
    // La famille et un professeur ne créent pas de crédit.
    assert!(matches!(ent.proposer_credit_for_actor(etab, c.parent_lea.user_id, PARENT, &credit(c.foyer_lea_id, 1000)).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.proposer_credit_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), &credit(c.foyer_lea_id, 1000)).await, Err(EntDbError::Forbidden)));
    // Justification et motif obligatoires, montant borné ; trop-perçu et avoir ne se saisissent pas à la main.
    let mut sans = credit(c.foyer_lea_id, 1000);
    sans.justification = " ".into();
    assert!(ent.proposer_credit_for_actor(etab, c.compta.user_id, compta, &sans).await.is_err());
    let mut faux = credit(c.foyer_lea_id, 1000);
    faux.motif_credit = "trop_percu".into();
    assert!(ent.proposer_credit_for_actor(etab, c.compta.user_id, compta, &faux).await.is_err());
    assert!(ent.proposer_credit_for_actor(etab, c.compta.user_id, compta, &credit(c.foyer_lea_id, 0)).await.is_err());
    let r = ent.proposer_credit_for_actor(etab, c.compta.user_id, compta, &credit(c.foyer_lea_id, 2500)).await.expect("crédit");
    assert_eq!((r.etat.as_str(), r.source.as_str(), r.montant_centimes), ("propose", "manuel", 2500));
    assert!(r.iban_masque.is_none() && r.mode.is_none());
    // Cloisonnement : l'autre foyer ne le voit pas et ne peut pas répondre.
    let chez_tom = ent.remboursements_for_actor(etab, c.parent_tom.user_id, PARENT, None, None).await.expect("liste");
    assert!(chez_tom.iter().all(|x| x.id != r.id));
    let choix = ChoisirRemboursementBody { mode: "cheque".into(), iban_origine: None, iban: None, bic: None, titulaire: None, facture_id: None };
    assert!(ent.choisir_remboursement_for_actor(etab, c.parent_tom.user_id, PARENT, r.id, &choix).await.is_err());
    assert!(matches!(ent.choisir_remboursement_for_actor(etab, c.compta.user_id, compta, r.id, &choix).await, Err(EntDbError::Forbidden)));
    // Le payeur du foyer le voit ; un crédit manuel ne s'impute pas (aucune pièce source).
    let chez_lea = ent.remboursements_for_actor(etab, c.parent_lea.user_id, PARENT, None, None).await.expect("liste");
    assert!(chez_lea.iter().any(|x| x.id == r.id));
    let imput = ChoisirRemboursementBody { mode: "imputation".into(), iban_origine: None, iban: None, bic: None, titulaire: None, facture_id: Some(Uuid::new_v4()) };
    assert!(ent.choisir_remboursement_for_actor(etab, c.parent_lea.user_id, PARENT, r.id, &imput).await.is_err());
    // Un IBAN saisi invalide (clé modulo 97) est refusé avant toute écriture.
    let mauvais = ChoisirRemboursementBody { mode: "virement".into(), iban_origine: Some("saisi".into()), iban: Some("FR14 2004 1010 0505 0001 3M02 607".into()), bic: None, titulaire: Some("Lily Potter".into()), facture_id: None };
    assert!(ent.choisir_remboursement_for_actor(etab, c.parent_lea.user_id, PARENT, r.id, &mauvais).await.is_err());
    // La base garde le montant, le foyer et la source.
    assert!(sqlx::query("UPDATE ent_fin_remboursement SET montant_centimes = 1 WHERE id = $1").bind(r.id).execute(ent.pool_verif()).await.is_err());
    // Le payeur refuse : état terminal, plus aucun changement.
    let refuse = ent.refuser_remboursement_for_actor(etab, c.parent_lea.user_id, PARENT, r.id, Some("Je n'en veux pas")).await.expect("refus");
    assert_eq!(refuse.etat, "refuse");
    assert!(ent.choisir_remboursement_for_actor(etab, c.parent_lea.user_id, PARENT, r.id, &choix).await.is_err());
    assert!(sqlx::query("UPDATE ent_fin_remboursement SET etat = 'propose' WHERE id = $1").bind(r.id).execute(ent.pool_verif()).await.is_err());
}

#[tokio::test]
async fn lot_de_virements_refuse_ce_qui_n_est_pas_un_virement_accepte_et_droits_du_lot() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let compta = Role::Compta.as_str();
    let r = ent.proposer_credit_for_actor(etab, c.compta.user_id, compta, &credit(c.foyer_tom_id, 1800)).await.expect("crédit");
    let jour = chrono::NaiveDate::from_ymd_opt(2030, 6, 12).unwrap();
    let b = PreparerLotRemboursementBody { remboursement_ids: vec![r.id], date_execution: jour };
    // Un crédit seulement proposé (ni accepté ni en virement) n'entre pas dans un lot.
    assert!(ent.preparer_lot_remboursements_for_actor(etab, c.compta.user_id, compta, &b).await.is_err());
    // La famille et un professeur ne préparent pas de lot ; lot vide refusé.
    assert!(matches!(ent.preparer_lot_remboursements_for_actor(etab, c.parent_tom.user_id, PARENT, &b).await, Err(EntDbError::Forbidden)));
    assert!(ent.preparer_lot_remboursements_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), &b).await.is_err());
    let vide = PreparerLotRemboursementBody { remboursement_ids: vec![], date_execution: jour };
    assert!(ent.preparer_lot_remboursements_for_actor(etab, c.compta.user_id, compta, &vide).await.is_err());
    // Le chèque : ni lot ni fichier, la comptabilité le remet.
    let cheque = ChoisirRemboursementBody { mode: "cheque".into(), iban_origine: None, iban: None, bic: None, titulaire: None, facture_id: None };
    let choisi = ent.choisir_remboursement_for_actor(etab, c.parent_tom.user_id, PARENT, r.id, &cheque).await.expect("choix");
    assert_eq!((choisi.etat.as_str(), choisi.mode.as_deref()), ("accepte", Some("cheque")));
    assert!(ent.preparer_lot_remboursements_for_actor(etab, c.compta.user_id, compta, &b).await.is_err());
    let verse = ent.remettre_cheque_remboursement_for_actor(etab, c.compta.user_id, compta, r.id, Some("CHQ-1")).await.expect("chèque");
    assert_eq!(verse.etat, "verse");
    // Le lot est visible de la comptabilité seule.
    assert!(ent.lots_remboursement_for_actor(etab, c.compta.user_id, compta).await.is_ok());
    assert!(matches!(ent.lots_remboursement_for_actor(etab, c.parent_tom.user_id, PARENT).await, Err(EntDbError::Forbidden)));
}
