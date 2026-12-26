//! Socle 25, lot P1b : enveloppes de l'accueil (PAY-156, PAY-157 ; CF-62). Migration 5501.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use ent_auth::Role;
use ent_types::paiements_caisse::*;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |e| { e.install_mail_dry_run(); }).await)
}

fn body(moyen: &str, montant: i64) -> RecevoirEnveloppeBody {
    RecevoirEnveloppeBody { moyen: moyen.into(), montant_declare_centimes: montant, compte_id: None, depose_par: None }
}

#[tokio::test]
async fn enveloppe_recue_a_l_accueil_puis_receptionnee_avec_ecart_motive() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (acc, compta) = (c.administratif.user_id, c.compta.user_id);
    let (ra, rc) = (Role::Administratif.as_str(), Role::Compta.as_str());
    // Le guichet reçoit ; il ne réceptionne pas.
    let e1 = ent.recevoir_enveloppe_for_actor(etab, acc, ra, &body("cheque", 45_000)).await.expect("reçue");
    let e2 = ent.recevoir_enveloppe_for_actor(etab, acc, ra, &body("especes", 8_000)).await.unwrap();
    assert_eq!(e2.numero_recu, e1.numero_recu + 1, "reçus d'accueil numérotés sans trou");
    assert_eq!(e1.statut, "a_remettre");
    assert!(matches!(
        ent.receptionner_enveloppe_for_actor(etab, acc, ra, e1.id, &ReceptionnerEnveloppeBody { montant_compte_centimes: 45_000, motif_ecart: None }).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(ent.enveloppes_for_actor(etab, acc, ra).await, Err(EntDbError::Forbidden)));
    // Espèces au-delà du plafond, moyen inconnu, montant nul : refusés.
    assert!(ent.recevoir_enveloppe_for_actor(etab, acc, ra, &body("especes", 100_001)).await.is_err());
    assert!(ent.recevoir_enveloppe_for_actor(etab, acc, ra, &body("virement", 100)).await.is_err());
    assert!(ent.recevoir_enveloppe_for_actor(etab, acc, ra, &body("cheque", 0)).await.is_err());
    // Réception juste : sans motif.
    let ok = ent
        .receptionner_enveloppe_for_actor(etab, compta, rc, e1.id, &ReceptionnerEnveloppeBody { montant_compte_centimes: 45_000, motif_ecart: None })
        .await
        .expect("réception");
    assert_eq!((ok.statut.as_str(), ok.montant_compte_centimes), ("receptionnee", Some(45_000)));
    // Écart : motif exigé (CF-62) ; une fois réceptionnée, plus rien ne change.
    let sans = ReceptionnerEnveloppeBody { montant_compte_centimes: 7_500, motif_ecart: None };
    assert!(matches!(ent.receptionner_enveloppe_for_actor(etab, compta, rc, e2.id, &sans).await, Err(EntDbError::SaisieInvalide(_))));
    let avec = ReceptionnerEnveloppeBody { montant_compte_centimes: 7_500, motif_ecart: Some("billet de 5 € manquant".into()) };
    let r2 = ent.receptionner_enveloppe_for_actor(etab, compta, rc, e2.id, &avec).await.unwrap();
    assert_eq!(r2.motif_ecart.as_deref(), Some("billet de 5 € manquant"));
    assert!(ent.receptionner_enveloppe_for_actor(etab, compta, rc, e2.id, &avec).await.is_err());
    assert!(ent.annuler_enveloppe_for_actor(etab, compta, rc, e2.id, &ContrePasserBody { motif: "erreur".into() }).await.is_err());
    // Aucun montant dans les événements.
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type LIKE 'paiements.enveloppe%' AND payload::text ~* 'centimes|montant'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn annulation_cloisonnement_et_gardes_sql() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (acc, compta) = (c.administratif.user_id, c.compta.user_id);
    let (ra, rc) = (Role::Administratif.as_str(), Role::Compta.as_str());
    let e = ent.recevoir_enveloppe_for_actor(etab, acc, ra, &body("cheque", 1_000)).await.unwrap();
    assert!(ent.annuler_enveloppe_for_actor(etab, compta, rc, e.id, &ContrePasserBody { motif: "x".into() }).await.is_err());
    // Compte inconnu refusé ; un parent n'a aucun accès.
    let mut inconnu = body("cheque", 100);
    inconnu.compte_id = Some(Uuid::new_v4());
    assert!(ent.recevoir_enveloppe_for_actor(etab, acc, ra, &inconnu).await.is_err());
    assert!(matches!(ent.recevoir_enveloppe_for_actor(etab, c.parent_lea.user_id, Role::Parent.as_str(), &body("cheque", 100)).await, Err(EntDbError::Forbidden)));
    // Un autre établissement ne la voit pas.
    let (_, autre) = labo().await.unwrap();
    assert!(ent.annuler_enveloppe_for_actor(autre.etablissement_id, autre.compta.user_id, rc, e.id, &ContrePasserBody { motif: "intrusion".into() }).await.is_err());
    let a = ent.annuler_enveloppe_for_actor(etab, compta, rc, e.id, &ContrePasserBody { motif: "saisie en double".into() }).await.unwrap();
    assert_eq!(a.statut, "annulee");
    assert!(ent.receptionner_enveloppe_for_actor(etab, compta, rc, e.id, &ReceptionnerEnveloppeBody { montant_compte_centimes: 1_000, motif_ecart: None }).await.is_err());
    // De la part de qui : gardé, relu par la comptabilité, borné, et figé une fois l'enveloppe enregistrée.
    let mut nommee = body("cheque", 2_000);
    nommee.depose_par = Some("  Famille Martin  ".into());
    let n = ent.recevoir_enveloppe_for_actor(etab, acc, ra, &nommee).await.unwrap();
    assert_eq!(n.depose_par.as_deref(), Some("Famille Martin"));
    let lues = ent.enveloppes_for_actor(etab, compta, rc).await.unwrap();
    assert!(lues.iter().any(|x| x.id == n.id && x.depose_par.as_deref() == Some("Famille Martin")));
    nommee.depose_par = Some("M".into());
    assert!(matches!(ent.recevoir_enveloppe_for_actor(etab, acc, ra, &nommee).await, Err(EntDbError::SaisieInvalide(_))));
    // Gardes SQL : pas de suppression, pas de réécriture du montant déclaré.
    let pool = ent.pool_verif();
    assert!(sqlx::query("DELETE FROM ent_fin_enveloppe WHERE id = $1").bind(e.id).execute(pool).await.is_err());
    assert!(sqlx::query("UPDATE ent_fin_enveloppe SET statut = 'annulee', annulee_par = recue_par, annulee_le = now(), motif_annulation = 'essai', depose_par = 'Autre' WHERE id = $1").bind(n.id).execute(pool).await.is_err());
    assert!(sqlx::query("UPDATE ent_fin_enveloppe SET montant_declare_centimes = 5 WHERE id = $1").bind(e.id).execute(pool).await.is_err());
}
