//! Fiches 18 à 34, manques de sécurité, d'argent et d'usage : compte propre (25 P1, 24 F15), somme attendue d'un organisme
//! (25 P14), caducité des mandats (25 P2), rappels et confidentialité des rendez-vous (19 AG4, AG9).
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::finances::aujourd_hui;
use crate::ref_commun::Acteur;
use crate::tests_paiements_p3::{compta, direction, famille, labo};
use chrono::{Duration, Utc};
use ent_types::paiements_reglement::EncaisserBody;
use uuid::Uuid;

fn reglement(foyer: Uuid, montant: i64) -> EncaisserBody {
    EncaisserBody {
        foyer_id: foyer,
        moyen: "cheque".into(),
        montant_centimes: montant,
        recu_le: None,
        reference: None,
        payeur_libelle: None,
        imputations: None,
        cle_idempotence: None,
    }
}

#[tokio::test]
async fn personne_ne_traite_son_propre_compte() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (du, dr) = direction(&c);
    let echeance = aujourd_hui() + Duration::days(30);
    // Le comptable est lui-même le payeur de cette famille.
    let sienne = famille(&ent, &c, u, &[(1, 20_000, echeance)]).await;
    let refus = ent
        .encaisser_for_actor(etab, u, r, &reglement(sienne.foyer, 20_000))
        .await;
    assert!(refus.is_err(), "encaisser sur son propre compte");
    // Un collègue peut le faire.
    ent.encaisser_for_actor(etab, du, dr, &reglement(sienne.foyer, 20_000))
        .await
        .expect("un autre personnel encaisse");
    // Une autre famille reste traitée normalement par le comptable.
    let autre = famille(&ent, &c, c.parent_lea.user_id, &[(1, 10_000, echeance)]).await;
    ent.encaisser_for_actor(etab, u, r, &reglement(autre.foyer, 10_000))
        .await
        .expect("compte d'un tiers");
}

#[tokio::test]
async fn somme_attendue_d_un_organisme_non_reclamee_a_la_famille() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let passee = aujourd_hui() - Duration::days(60);
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 20_000, passee)]).await;
    sqlx::query(
        "INSERT INTO ent_pay_organisme_attente (id, etablissement_id, numero, organisme, objet, montant_centimes, mandatement_attendu_le, cree_par, facture_id)
         VALUES ($1, $2, 900001, 'Département', 'Bourse', 20000, $5, $3, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(u)
    .bind(f.facture)
    .bind(aujourd_hui())
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let relances = ent.proposer_relances_for_actor(etab, u, r).await.unwrap();
    assert!(
        relances.proposees.iter().all(|x| x.facture_id != f.facture),
        "rien à réclamer à la famille"
    );
    // La somme reçue ne se déduit plus ; la suivante ne règle qu'une part : la famille n'est relancée que du reste, à la
    // proposition comme à l'actualisation.
    sqlx::query("UPDATE ent_pay_organisme_attente SET recu_le = $3 WHERE etablissement_id = $1 AND facture_id = $2")
        .bind(etab)
        .bind(f.facture)
        .bind(aujourd_hui())
        .execute(ent.pool_verif())
        .await
        .expect("la réception se pose");
    let retouche = sqlx::query("UPDATE ent_pay_organisme_attente SET recu_le = NULL WHERE etablissement_id = $1 AND facture_id = $2")
        .bind(etab)
        .bind(f.facture)
        .execute(ent.pool_verif())
        .await;
    assert!(retouche.is_err(), "une réception ne se retire pas");
    sqlx::query(
        "INSERT INTO ent_pay_organisme_attente (id, etablissement_id, numero, organisme, objet, montant_centimes, mandatement_attendu_le, cree_par, facture_id)
         VALUES ($1, $2, 900002, 'Commune', 'Aide', 15000, $5, $3, $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(u)
    .bind(f.facture)
    .bind(aujourd_hui())
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let relances = ent.proposer_relances_for_actor(etab, u, r).await.unwrap();
    let la_notre = relances
        .proposees
        .iter()
        .find(|x| x.facture_id == f.facture)
        .expect("le reste est relancé");
    assert_eq!(la_notre.montant_du_centimes, 5_000);
    let mut tx = ent.pool_verif().begin().await.unwrap();
    crate::finances_auto::actualiser_relances_facture(&mut tx, etab, f.facture)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let du: i64 = sqlx::query_scalar("SELECT montant_du_centimes FROM ent_fin_relance WHERE etablissement_id = $1 AND facture_id = $2 AND statut = 'proposee'")
        .bind(etab)
        .bind(f.facture)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        du, 5_000,
        "l'actualisation ne remet pas la part de l'organisme"
    );
}

#[tokio::test]
async fn mandat_sans_collecte_depuis_36_mois_devient_caduc_apres_avis() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 5_000, aujourd_hui())]).await;
    sqlx::query("UPDATE ent_fac_sepa_mandat SET signe_at = now() - interval '40 months', created_at = now() - interval '40 months' WHERE id = $1")
        .bind(f.mandat)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let statut = |ent: &PgEnt| {
        let pool = ent.pool_verif().clone();
        let id = f.mandat;
        async move {
            sqlx::query_scalar::<_, String>("SELECT statut FROM ent_fac_sepa_mandat WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    ent.rendre_mandats_caducs(etab, aujourd_hui())
        .await
        .unwrap();
    assert_eq!(statut(&ent).await, "actif", "l'avis précède la caducité");
    ent.rendre_mandats_caducs(etab, aujourd_hui() + Duration::days(31))
        .await
        .unwrap();
    assert_eq!(statut(&ent).await, "caduc");
}

#[tokio::test]
async fn rendez_vous_restreint_rappele_une_fois_et_hote_tu_a_l_accueil() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (du, dr) = direction(&c);
    let id = Uuid::new_v4();
    let debut = Utc::now() + Duration::hours(3);
    sqlx::query(
        "INSERT INTO ent_agenda_rdv (id, etablissement_id, eleve_id, nature, hote_user_id, initiative, demande_par_user_id, statut, debut, fin)
         VALUES ($1, $2, $3, 'psychologue', $4, 'personnel', $4, 'confirme', $5, $5 + interval '30 minutes')",
    )
    .bind(id)
    .bind(etab)
    .bind(c.eleve_lea_id)
    .bind(du)
    .bind(debut)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_agenda_rdv_participant (id, etablissement_id, rdv_id, user_id, role) VALUES ($1, $2, $3, $4, 'responsable')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(c.parent_lea.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.agenda_rappels_rdv(Utc::now(), Some(etab))
            .await
            .unwrap()
            >= 1
    );
    assert_eq!(
        ent.agenda_rappels_rdv(Utc::now(), Some(etab))
            .await
            .unwrap(),
        0,
        "un seul rappel par date"
    );
    let a = Acteur {
        etablissement_id: etab,
        user_id: du,
        role: dr,
    };
    let le: chrono::NaiveDate =
        sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE 'Europe/Paris')::date")
            .bind(debut)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let jour = ent.agenda_accueil_jour(&a, Some(le)).await.unwrap();
    assert!(
        jour.elements.iter().any(|e| e.confidentiel),
        "le rendez-vous est bien attendu à l'accueil"
    );
    assert!(jour
        .elements
        .iter()
        .filter(|e| e.confidentiel)
        .all(|e| e.hote_nom.is_none()));
}
