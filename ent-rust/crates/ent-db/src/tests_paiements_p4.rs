//! Socle 25, lot P4 : R-transactions (migration 5507). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//!
//! Chaque scénario crée ses foyers, son mandat et sa facture dans une année lointaine tirée au hasard (un lot est unique par
//! mois) ; les instants sont injectés. On monte un lot **remis** par le chemin réel (pré-notification prouvée → lot → fichier →
//! remise), puis on y reçoit des avis de la banque.

use super::*;
use crate::paiements_pain008::{ajouter_jours_ouvres, jour_ouvre_suivant_ou_egal};
use crate::paiements_rtransactions::veille_ouvree;
use crate::paiements_rtransactions::*;
use crate::tests_paiements_p3::{
    annee_alea, compta, compter, couple_n3, creancier_pret, d, famille, labo, midi, Famille, PARENT,
};
use chrono::{Duration, NaiveDate};
use ent_auth::Role;
use ent_types::paiements_prelevements::*;
use ent_types::paiements_rtransactions::*;
use uuid::Uuid;

const IBAN_CRED: &str = "FR14 2004 1010 0505 0001 3M02 606";

struct Montage {
    lot: Uuid,
    /// Jour de règlement du prélèvement de mars.
    reglement: NaiveDate,
    prelevements: Vec<Uuid>,
}

/// Pré-notifie, prépare, valide, génère et remet le lot de mars pour les familles données (une échéance de mars chacune).
async fn lot_remis(ent: &PgEnt, c: &LaboCast, familles: &[&Famille], an: i32) -> Montage {
    let etab = c.etablissement_id;
    let ((_, _), (vu, vr)) = couple_n3(ent, c).await;
    let (gu, gr) = compta(c);
    let jour = d(an, 2, 10);
    let maintenant = midi(jour);
    for f in familles {
        let rap = ent
            .preparer_prenotifications(etab, gu, gr, Some(f.foyer), jour, maintenant)
            .await
            .unwrap();
        assert_eq!(rap.creees, 1, "{rap:?}");
        let p = ent
            .prenotifications_for_actor(etab, gu, gr, Some(f.foyer))
            .await
            .unwrap()
            .remove(0);
        if p.remise_prouvee_le.is_none() {
            ent.remise_courrier(
                etab,
                gu,
                gr,
                p.id,
                &RemiseCourrierBody {
                    jour,
                    reference: "LRAR P4".into(),
                },
                jour,
            )
            .await
            .unwrap();
        }
    }
    let lot = ent
        .preparer_lot(
            etab,
            gu,
            gr,
            &PreparerLotBody {
                mois: format!("{an}-03"),
                serie: None,
                exclure_foyers: vec![],
            },
            jour,
            maintenant,
        )
        .await
        .unwrap();
    assert_eq!(
        lot.lot.nb_lignes as usize,
        familles.len(),
        "{:?}",
        lot.ecartes
    );
    ent.valider_lot(etab, vu, vr, lot.lot.id, maintenant)
        .await
        .unwrap();
    ent.fichier_lot(etab, vu, vr, lot.lot.id, maintenant)
        .await
        .unwrap();
    ent.remettre_lot(
        etab,
        vu,
        vr,
        lot.lot.id,
        &RemettreLotBody {
            mode: None,
            reference: Some("dépôt P4".into()),
            depose_le: None,
        },
        jour,
        maintenant,
    )
    .await
    .unwrap();
    let mut prelevements = Vec::new();
    for f in familles {
        let (p,): (Uuid,) = sqlx::query_as(
            "SELECT id FROM ent_fac_sepa_prelevement WHERE lot_id = $1 AND foyer_id = $2",
        )
        .bind(lot.lot.id)
        .bind(f.foyer)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        prelevements.push(p);
    }
    Montage {
        lot: lot.lot.id,
        reglement: jour_ouvre_suivant_ou_egal(d(an, 3, 5)),
        prelevements,
    }
}

fn corps(
    nature: &str,
    prelevement: Uuid,
    code: &str,
    recue: Option<NaiveDate>,
    motif: Option<&str>,
) -> EnregistrerRtransactionBody {
    EnregistrerRtransactionBody {
        type_rtransaction: nature.into(),
        prelevement_id: prelevement,
        code: code.into(),
        recue_le: recue,
        motif: motif.map(str::to_string),
    }
}

async fn statut_prelevement(ent: &PgEnt, p: Uuid) -> String {
    sqlx::query_as::<_, (String,)>("SELECT statut FROM ent_fac_sepa_prelevement WHERE id = $1")
        .bind(p)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
        .0
}

async fn statut_lot(ent: &PgEnt, l: Uuid) -> String {
    sqlx::query_as::<_, (String,)>("SELECT statut FROM ent_pay_lot WHERE id = $1")
        .bind(l)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn rejet_motif_normalise_suite_et_representation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    let jour = d(an, 2, 10);
    let lea = c.parent_lea.user_id;
    creancier_pret(&ent, &c, IBAN_CRED).await;
    let a = famille(
        &ent,
        &c,
        lea,
        &[(1, 10_000, d(an, 3, 5)), (2, 9_000, d(an + 1, 3, 5))],
    )
    .await;
    let b = famille(
        &ent,
        &c,
        lea,
        &[(1, 7_000, d(an, 3, 5)), (2, 8_000, d(an + 1, 3, 5))],
    )
    .await;
    let m = lot_remis(&ent, &c, &[&a, &b], an).await;
    let (pa, pb) = (m.prelevements[0], m.prelevements[1]);

    // Refus : famille et professeur n'enregistrent rien ; motif inconnu ; nature qui ne va pas avec le motif.
    assert!(matches!(
        ent.enregistrer_rtransaction(
            etab,
            lea,
            PARENT,
            &corps("reject", pa, "AM04", None, None),
            jour
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.enregistrer_rtransaction(
            etab,
            c.prof.user_id,
            Role::Prof.as_str(),
            &corps("reject", pa, "AM04", None, None),
            jour
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.enregistrer_rtransaction(etab, gu, gr, &corps("reject", pa, "ZZ99", None, None), jour)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(
        matches!(
            ent.enregistrer_rtransaction(
                etab,
                gu,
                gr,
                &corps("reject", pa, "DUPL", None, None),
                jour
            )
            .await,
            Err(EntDbError::SaisieInvalide(_))
        ),
        "DUPL est un geste de l'établissement, pas un avis de banque"
    );
    assert!(
        matches!(
            ent.enregistrer_rtransaction(
                etab,
                gu,
                gr,
                &corps("reject", pa, "AM04", Some(jour + Duration::days(1)), None),
                jour
            )
            .await,
            Err(EntDbError::SaisieInvalide(_))
        ),
        "avis daté du futur"
    );

    // Provision insuffisante : le prélèvement est rejeté, l'échéance rouverte, le motif est celui du référentiel versionné.
    let r = ent
        .enregistrer_rtransaction(etab, gu, gr, &corps("reject", pa, "AM04", None, None), jour)
        .await
        .unwrap();
    assert_eq!(r.type_rtransaction, "reject");
    assert_eq!(r.suite, "representation");
    assert_eq!(
        (r.code_motif.as_str(), r.libelle_motif.as_str()),
        ("AM04", "Provision insuffisante")
    );
    assert_eq!(r.referentiel_version, REFERENTIEL_VERSION);
    assert_eq!(r.frais_centimes, 0, "frais de rejet : 0 par défaut (Q-F21)");
    assert!(!r.mandat_suspendu && !r.encaissement_contrepasse && r.numero >= 1);
    assert!(
        r.explication.contains("100,00 €") && r.explication.contains("nouvelle pré-notification"),
        "{}",
        r.explication
    );
    assert_eq!(statut_prelevement(&ent, pa).await, "rejete");
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.rejet' AND corps LIKE '%100,00 €%'", lea).await, 1);
    // Un seul avis par prélèvement ; le lot reste remis tant qu'un autre prélèvement est en cours.
    assert!(matches!(
        ent.enregistrer_rtransaction(etab, gu, gr, &corps("reject", pa, "AM04", None, None), jour)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert_eq!(statut_lot(&ent, m.lot).await, "remis");

    // Le premier rejet ne fait pas passer la famille au paiement manuel ; le mode reste « prélèvement ».
    assert_ne!(
        ent.compte_foyer_for_actor(etab, gu, gr, a.foyer)
            .await
            .unwrap()
            .mode_paiement,
        "manuel"
    );

    // Compte clôturé (motif définitif) : retour au paiement manuel dès le premier rejet, expliqué ; le lot n'a plus rien en cours.
    let rb = ent
        .enregistrer_rtransaction(etab, gu, gr, &corps("reject", pb, "AC04", None, None), jour)
        .await
        .unwrap();
    assert_eq!(rb.suite, "paiement_manuel");
    assert!(
        rb.definitif
            && rb
                .raison_manuel
                .as_deref()
                .is_some_and(|x| x.contains("définitif"))
    );
    assert!(rb.explication.contains("ne seront plus prélevées"));
    assert_eq!(
        ent.compte_foyer_for_actor(etab, gu, gr, b.foyer)
            .await
            .unwrap()
            .mode_paiement,
        "manuel"
    );
    assert_eq!(
        statut_lot(&ent, m.lot).await,
        "annule",
        "tous les prélèvements du lot sont rejetés : le lot s'annule, le mois peut être refait"
    );

    // La re-présentation passe par une pré-notification **spécifique** ; refusée si la famille est passée au manuel.
    assert!(matches!(
        ent.representer_rtransaction(
            etab,
            gu,
            gr,
            rb.id,
            &RepresentationBody { date: d(an, 4, 20) },
            jour,
            midi(jour)
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(
        matches!(
            ent.representer_rtransaction(
                etab,
                gu,
                gr,
                r.id,
                &RepresentationBody {
                    date: jour + Duration::days(1)
                },
                jour,
                midi(jour)
            )
            .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "le délai de pré-notification n'est pas respecté"
    );
    assert!(matches!(
        ent.representer_rtransaction(
            etab,
            lea,
            PARENT,
            r.id,
            &RepresentationBody { date: d(an, 4, 20) },
            jour,
            midi(jour)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // (Le mandat est actif, l'échéance de mars est rouverte : la date doit rester dans le futur de la pré-notification.)
    let rep = ent
        .representer_rtransaction(
            etab,
            gu,
            gr,
            r.id,
            &RepresentationBody { date: d(an, 4, 20) },
            jour,
            midi(jour) + Duration::hours(2),
        )
        .await
        .unwrap();
    assert_eq!(rep.id, r.id);
    let (nature, date_prevue): (String, NaiveDate) = sqlx::query_as(
        "SELECT p.nature, l.date_prevue FROM ent_pay_prenotification p JOIN ent_pay_prenotification_echeance l ON l.prenotification_id = p.id
          WHERE l.echeance_id = $1 ORDER BY p.cree_le DESC LIMIT 1",
    )
    .bind(a.echeances[0])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(nature, "specifique");
    assert_eq!(date_prevue, jour_ouvre_suivant_ou_egal(d(an, 4, 20)));
    assert!(
        matches!(
            ent.representer_rtransaction(
                etab,
                gu,
                gr,
                r.id,
                &RepresentationBody { date: d(an, 4, 20) },
                jour,
                midi(jour)
            )
            .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "déjà annoncée de nouveau pour ce jour"
    );

    // Aucune R-transaction ne se modifie ni ne se supprime ; aucun IBAN ni montant dans les événements.
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_pay_rtransaction SET code_motif = 'AC04' WHERE id = $1")
            .bind(r.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_pay_rtransaction WHERE id = $1")
            .bind(r.id)
            .execute(pool)
            .await
            .is_err()
    );
    let (fuite,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type LIKE 'paiements.rtransaction%' AND payload::text ~* 'iban|DE89|centimes|montant'")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(fuite, 0);

    // Cloisonnement : le payeur voit l'incident expliqué (jamais le motif interne d'un geste de l'établissement) ; l'autre parent non.
    let vus = ent
        .incidents_famille_for_actor(etab, lea, PARENT)
        .await
        .unwrap();
    assert!(vus
        .iter()
        .any(|i| i.id == r.id && i.explication == r.explication));
    assert!(ent
        .incidents_famille_for_actor(etab, c.parent_tom.user_id, PARENT)
        .await
        .unwrap()
        .iter()
        .all(|i| i.id != r.id));
    assert!(matches!(
        ent.incidents_famille_for_actor(etab, c.prof.user_id, Role::Prof.as_str())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.rtransactions_for_actor(etab, lea, PARENT, None, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let liste = ent
        .rtransactions_for_actor(etab, gu, gr, Some(a.foyer), Some("reject"))
        .await
        .unwrap();
    assert_eq!(liste.len(), 1);
}

#[tokio::test]
async fn deuxieme_rejet_en_365_jours_ramene_au_paiement_manuel_et_cause_etablissement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    let jour = d(an, 2, 10);
    creancier_pret(&ent, &c, IBAN_CRED).await;
    // Un foyer, deux échéances (mars de deux années) : deux lots, donc deux prélèvements rejetés pour le même foyer.
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 6_000, d(an, 3, 5))]).await;
    let g = famille(&ent, &c, c.parent_lea.user_id, &[(1, 6_500, d(an, 3, 5))]).await;
    let m = lot_remis(&ent, &c, &[&f, &g], an).await;
    // Cause de l'établissement (identifiant créancier non reconnu) : aucun frais, jamais compté, jamais le manuel.
    let r = ent
        .enregistrer_rtransaction(
            etab,
            gu,
            gr,
            &corps("reject", m.prelevements[0], "BE05", None, None),
            jour,
        )
        .await
        .unwrap();
    assert!(r.cause_etablissement && r.suite == "representation" && r.frais_centimes == 0);
    assert!(r.explication.contains("notre fait"));
    assert_ne!(
        ent.compte_foyer_for_actor(etab, gu, gr, f.foyer)
            .await
            .unwrap()
            .mode_paiement,
        "manuel"
    );
    // Compte : une cause de l'établissement n'est pas un rejet de la famille.
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_rejet r WHERE r.foyer_id = $1 AND NOT EXISTS (SELECT 1 FROM ent_pay_rtransaction t WHERE t.prelevement_id = r.prelevement_id AND t.cause_etablissement)",
    )
    .bind(f.foyer)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0);
    // Un FRST rejeté ne rend pas le suivant FRST : le mandat est compté comme ayant servi dès qu'une R-transaction le touche.
    let (servi,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fac_sepa_prelevement p WHERE p.mandat_id = $1 AND (p.statut IN ('exporte','execute') OR EXISTS (SELECT 1 FROM ent_pay_rtransaction r WHERE r.prelevement_id = p.id))",
    )
    .bind(f.mandat)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(servi, 1);
}

#[tokio::test]
async fn retour_contrepasse_l_encaissement_rouvre_la_facture_et_annule_la_quittance() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let ((_, _), (vu, vr)) = couple_n3(&ent, &c).await;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    creancier_pret(&ent, &c, IBAN_CRED).await;
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 12_000, d(an, 3, 5))]).await;
    let m = lot_remis(&ent, &c, &[&f], an).await;
    let pool = ent.pool_verif();
    // Un retour sur un prélèvement pas encore réglé n'existe pas (c'est un rejet).
    assert!(matches!(
        ent.enregistrer_rtransaction(
            etab,
            gu,
            gr,
            &corps("return", m.prelevements[0], "AM04", None, None),
            m.reglement - Duration::days(1)
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Exécution constatée (J+5 ouvrés) : encaissement, facture soldée et lettrée.
    let rap = ent
        .constater_lot(etab, vu, vr, m.lot, m.reglement + Duration::days(9))
        .await
        .unwrap();
    assert_eq!(rap.executes, 1);
    let (statut, code): (String, Option<String>) = sqlx::query_as(
        "SELECT f.statut, (SELECT max(code) FROM ent_fin_lettrage WHERE facture_id = f.id) FROM ent_fac_facture f WHERE f.id = $1",
    )
    .bind(f.facture)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(statut, "soldee");
    assert!(code.is_some());
    let (enc,): (Uuid,) =
        sqlx::query_as("SELECT encaissement_id FROM ent_fac_sepa_prelevement WHERE id = $1")
            .bind(m.prelevements[0])
            .fetch_one(pool)
            .await
            .unwrap();
    // Une quittance a été émise à l'encaissement (chemin des quittances) : elle sera annulée par une pièce d'annulation.
    let quittance = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_quittance (id, etablissement_id, foyer_id, facture_id, encaissement_id, numero, montant_centimes, moyen) VALUES ($1,$2,$3,$4,$5,$6,12000,'prelevement')")
        .bind(quittance)
        .bind(etab)
        .bind(f.foyer)
        .bind(f.facture)
        .bind(enc)
        .bind(format!("Q-P4-{}", &quittance.simple().to_string()[..8]))
        .execute(pool)
        .await
        .unwrap();
    // Plus de 5 jours ouvrés après le règlement : ce n'est plus un retour mais un remboursement.
    let trop_tard = ajouter_jours_ouvres(m.reglement, 6);
    assert!(matches!(
        ent.enregistrer_rtransaction(
            etab,
            gu,
            gr,
            &corps("return", m.prelevements[0], "AM04", Some(trop_tard), None),
            trop_tard
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Retour dans le délai : contre-passation exacte, facture rouverte, lettrage défait, quittance annulée.
    let recue = ajouter_jours_ouvres(m.reglement, 3);
    let r = ent
        .enregistrer_rtransaction(
            etab,
            gu,
            gr,
            &corps("return", m.prelevements[0], "AM04", Some(recue), None),
            d(an, 3, 31),
        )
        .await
        .unwrap();
    assert_eq!(r.delai_ouvres, Some(3));
    assert!(r.encaissement_contrepasse && r.quittance_annulee);
    assert_eq!(r.suite, "representation");
    let net = compter(&ent, "SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fac_encaissement WHERE facture_id = $1", f.facture).await;
    assert_eq!(net, 0, "l'encaissement et sa contre-passation s'annulent");
    let (statut, code): (String, Option<String>) = sqlx::query_as(
        "SELECT f.statut, (SELECT max(code) FROM ent_fin_lettrage WHERE facture_id = f.id) FROM ent_fac_facture f WHERE f.id = $1",
    )
    .bind(f.facture)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(statut, "emise", "la facture soldée se rouvre");
    assert!(code.is_none(), "le lettrage posé se défait");
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_pay_quittance_annulation WHERE rtransaction_id = $1",
            r.id
        )
        .await,
        1
    );
    assert_eq!(statut_prelevement(&ent, m.prelevements[0]).await, "rejete");
    // L'échéance est de nouveau due : plus couverte.
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_rejet WHERE prelevement_id = $1",
            m.prelevements[0]
        )
        .await,
        1,
        "pièce de contre-passation comptable"
    );
    // L'encaissement d'origine ne change pas ; une contre-passation ne se falsifie pas.
    assert!(
        sqlx::query("UPDATE ent_fac_encaissement SET montant_centimes = 1 WHERE id = $1")
            .bind(enc)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_pay_quittance_annulation WHERE rtransaction_id = $1")
            .bind(r.id)
            .execute(pool)
            .await
            .is_err()
    );
    let fausse = sqlx::query("INSERT INTO ent_fac_encaissement (id, etablissement_id, facture_id, montant_centimes, moyen, contrepasse_encaissement_id) VALUES ($1,$2,$3,-5,'prelevement',$4)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(f.facture)
        .bind(enc)
        .execute(pool)
        .await;
    assert!(fausse.is_err(), "montant différent ou déjà contre-passée");
    // Le lot (exécuté) ne bouge pas ; le payeur reçoit l'avis.
    assert_eq!(statut_lot(&ent, m.lot).await, "execute");
    assert!(compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'paiements.rtransaction'", c.parent_lea.user_id).await >= 1);
}

#[tokio::test]
async fn remboursement_suspend_le_mandat_ouvre_l_enquete_et_suspend_les_relances() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let ((_, _), (vu, vr)) = couple_n3(&ent, &c).await;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    creancier_pret(&ent, &c, IBAN_CRED).await;
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 9_000, d(an, 3, 5))]).await;
    let m = lot_remis(&ent, &c, &[&f], an).await;
    let pool = ent.pool_verif();
    ent.constater_lot(etab, vu, vr, m.lot, m.reglement + Duration::days(9))
        .await
        .unwrap();
    // Le remboursement de 8 semaines arrive 30 jours après le débit.
    let recue = m.reglement + Duration::days(30);
    let r = ent
        .enregistrer_rtransaction(
            etab,
            gu,
            gr,
            &corps("refund", m.prelevements[0], "MD06", Some(recue), None),
            recue,
        )
        .await
        .unwrap();
    assert_eq!(r.fenetre.as_deref(), Some("8_semaines"));
    assert!(r.mandat_suspendu && r.encaissement_contrepasse);
    assert_eq!(r.suite, "echeance_rouverte");
    assert!(r.explication.contains("suspendu") && r.explication.contains("10 jours"));
    assert_eq!(r.pause_relances_jusqu, Some(recue + Duration::days(10)));
    let (st,): (String,) = sqlx::query_as("SELECT statut FROM ent_fac_sepa_mandat WHERE id = $1")
        .bind(f.mandat)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(st, "suspendu");
    assert_eq!(
        r.enquete.as_ref().map(|e| e.statut.as_str()),
        Some("ouverte")
    );
    // Aucune relance automatique pendant 10 jours.
    let susp = |jour: NaiveDate| {
        let q = sqlx::query_as::<_, (bool,)>("SELECT ent_pay_relances_suspendues($1, $2, $3)")
            .bind(etab)
            .bind(f.foyer)
            .bind(jour);
        async move { q.fetch_one(pool).await.unwrap().0 }
    };
    assert!(susp(recue + Duration::days(10)).await);
    assert!(!susp(recue + Duration::days(11)).await);
    // Enquête : pas de preuve conservée (mandat historique) → on ne peut pas conclure « non fondée ».
    assert!(matches!(
        ent.joindre_preuve_enquete_for_actor(etab, gu, gr, r.id)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let non_fondee = ConclureEnqueteBody {
        fondee: false,
        conclusion: "signature prouvée".into(),
    };
    assert!(matches!(
        ent.conclure_enquete_for_actor(etab, vu, vr, r.id, &non_fondee)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(
        sqlx::query("UPDATE ent_pay_rtr_enquete SET statut = 'close_non_fondee', conclusion = 'x', close_par = $2, close_le = now() WHERE rtransaction_id = $1")
            .bind(r.id)
            .bind(vu)
            .execute(pool)
            .await
            .is_err(),
        "la base refuse « non fondée » sans preuve"
    );
    // Avec une preuve de signature (mandat papier contrôlé), on la joint, puis on conclut « non fondée » : le mandat est réactivé.
    sqlx::query("INSERT INTO ent_fin_mandat_preuve (id, etablissement_id, mandat_id, version_numero, mode, signataire_user_id, texte_version, texte_sha256, canal, creancier_nom, creancier_ics) VALUES ($1,$2,$3,1,'papier',$4,'v1',repeat('a',64),'guichet','OGEC de test','FR12ZZZ123456')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(f.mandat)
        .bind(c.parent_lea.user_id)
        .execute(pool)
        .await
        .unwrap();
    let j = ent
        .joindre_preuve_enquete_for_actor(etab, gu, gr, r.id)
        .await
        .unwrap();
    let e = j.enquete.unwrap();
    assert_eq!(e.statut, "preuve_jointe");
    assert_eq!(
        e.preuve_texte_sha256.as_deref(),
        Some("a".repeat(64).as_str())
    );
    assert!(matches!(
        ent.joindre_preuve_enquete_for_actor(etab, gu, gr, r.id)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(
        matches!(
            ent.conclure_enquete_for_actor(etab, c.parent_lea.user_id, PARENT, r.id, &non_fondee)
                .await,
            Err(EntDbError::Forbidden)
        ),
        "la conclusion est un geste N3"
    );
    let close = ent
        .conclure_enquete_for_actor(etab, vu, vr, r.id, &non_fondee)
        .await
        .unwrap();
    assert_eq!(close.enquete.unwrap().statut, "close_non_fondee");
    let (st,): (String,) = sqlx::query_as("SELECT statut FROM ent_fac_sepa_mandat WHERE id = $1")
        .bind(f.mandat)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(st, "actif");
    assert!(
        matches!(
            ent.conclure_enquete_for_actor(
                etab,
                vu,
                vr,
                r.id,
                &ConclureEnqueteBody {
                    fondee: true,
                    conclusion: "x".into()
                }
            )
            .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "enquête close"
    );
}

#[tokio::test]
async fn annulation_par_l_etablissement_et_revocation_avant_reglement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let ((_, _), (vu, vr)) = couple_n3(&ent, &c).await;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    creancier_pret(&ent, &c, IBAN_CRED).await;
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 5_000, d(an, 3, 5))]).await;
    let g = famille(&ent, &c, c.parent_lea.user_id, &[(1, 6_000, d(an, 3, 5))]).await;
    let m = lot_remis(&ent, &c, &[&f, &g], an).await;
    let veille = veille_ouvree(m.reglement);
    // Révocation du lot : N3, motif obligatoire, au plus tard la veille ouvrée du règlement.
    let corps_lot = RevoquerLotBody {
        lot_id: m.lot,
        motif: "erreur de tarif constatée".into(),
        code: None,
    };
    assert!(matches!(
        ent.revoquer_lot(etab, c.parent_lea.user_id, PARENT, &corps_lot, d(an, 3, 1))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.revoquer_lot(
            etab,
            vu,
            vr,
            &RevoquerLotBody {
                motif: " ".into(),
                ..corps_lot.clone()
            },
            d(an, 3, 1)
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(
        matches!(
            ent.revoquer_lot(etab, vu, vr, &corps_lot, m.reglement)
                .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "le jour du règlement, trop tard"
    );
    // Une ligne seule : révoquée la veille ; l'autre reste en cours, le lot reste remis.
    let un = ent
        .enregistrer_rtransaction(
            etab,
            vu,
            vr,
            &corps(
                "revocation",
                m.prelevements[0],
                "CUST",
                None,
                Some("demande du payeur"),
            ),
            veille,
        )
        .await
        .unwrap();
    assert!(un.cause_etablissement && un.frais_centimes == 0 && !un.encaissement_contrepasse);
    assert_eq!(statut_prelevement(&ent, m.prelevements[0]).await, "annule");
    assert_eq!(statut_lot(&ent, m.lot).await, "remis");
    // Le reste du lot : révoqué ; plus rien en cours, le lot s'annule.
    let rap = ent
        .revoquer_lot(etab, vu, vr, &corps_lot, veille)
        .await
        .unwrap();
    assert_eq!(rap.revoquees.len(), 1);
    assert!(rap.lot_annule);
    assert_eq!(statut_lot(&ent, m.lot).await, "annule");
    assert!(matches!(
        ent.revoquer_lot(etab, vu, vr, &corps_lot, veille).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // La famille n'est pas pénalisée : toujours en prélèvement.
    assert_ne!(
        ent.compte_foyer_for_actor(etab, gu, gr, f.foyer)
            .await
            .unwrap()
            .mode_paiement,
        "manuel"
    );

    // Annulation d'un prélèvement déjà réglé (erreur de l'établissement) dans les 5 jours ouvrés.
    let an2 = annee_alea();
    let h = famille(&ent, &c, c.parent_lea.user_id, &[(1, 4_000, d(an2, 3, 5))]).await;
    let m2 = lot_remis(&ent, &c, &[&h], an2).await;
    ent.constater_lot(etab, vu, vr, m2.lot, m2.reglement + Duration::days(9))
        .await
        .unwrap();
    let recue = ajouter_jours_ouvres(m2.reglement, 4);
    assert!(
        matches!(
            ent.enregistrer_rtransaction(
                etab,
                vu,
                vr,
                &corps("reversal", m2.prelevements[0], "DUPL", Some(recue), None),
                recue
            )
            .await,
            Err(EntDbError::SaisieInvalide(_))
        ),
        "motif obligatoire pour un geste de l'établissement"
    );
    assert!(matches!(
        ent.enregistrer_rtransaction(
            etab,
            c.parent_lea.user_id,
            PARENT,
            &corps(
                "reversal",
                m2.prelevements[0],
                "DUPL",
                Some(recue),
                Some("double prélèvement")
            ),
            recue
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let r = ent
        .enregistrer_rtransaction(
            etab,
            vu,
            vr,
            &corps(
                "reversal",
                m2.prelevements[0],
                "DUPL",
                Some(recue),
                Some("double prélèvement"),
            ),
            recue,
        )
        .await
        .unwrap();
    assert!(
        r.cause_etablissement
            && r.encaissement_contrepasse
            && r.suite == "representation"
            && r.frais_centimes == 0
    );
    assert_eq!(compter(&ent, "SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fac_encaissement WHERE facture_id = $1", h.facture).await, 0);
    assert_ne!(
        ent.compte_foyer_for_actor(etab, gu, gr, h.foyer)
            .await
            .unwrap()
            .mode_paiement,
        "manuel"
    );
    // Le détail est lisible par la comptabilité et porte la version du référentiel.
    let d = ent
        .rtransaction_for_actor(etab, gu, gr, r.id)
        .await
        .unwrap();
    assert_eq!(d.referentiel_version, REFERENTIEL_VERSION);
    // Le payeur lit l'incident sans le motif interne.
    let vu_famille = ent
        .incidents_famille_for_actor(etab, c.parent_lea.user_id, PARENT)
        .await
        .unwrap();
    let i = vu_famille.iter().find(|i| i.id == r.id).unwrap();
    assert_eq!(i.libelle_motif, "Erreur de l'établissement");
    let _ = &Role::Prof;
}
