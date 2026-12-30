//! Contrôle des crédits (audit) : un crédit ne sort qu'une fois, l'imputer ne crée pas de trésorerie, un prélèvement rejeté
//! rouvre ce que son trop-perçu avait payé, le constat d'exécution crédite l'excédent. Sans `ENT_DATABASE_URL` : ignorés en
//! local et **en échec en CI**.

use super::*;
use crate::finances::aujourd_hui;
use crate::tests_paiements_p3::{compta, compter, d, famille, labo, Famille, PARENT};
use chrono::Duration;
use ent_types::finances_auto::{DeductionChoisie, DeductionsBody};
use ent_types::paiements_recouvrement::*;
use ent_types::paiements_reglement::EncaisserBody;
use ent_types::paiements_rtransactions::EnregistrerRtransactionBody;
use uuid::Uuid;

/// Foyer avec une facture de `du`, réglée par un chèque de `regle`.
async fn foyer_regle(ent: &PgEnt, c: &LaboCast, du: i64, regle: i64) -> Famille {
    let etab = c.etablissement_id;
    let (u, r) = compta(c);
    let echeance = aujourd_hui() + Duration::days(30);
    let f = famille(ent, c, c.parent_lea.user_id, &[(1, du, echeance)]).await;
    ent.encaisser_for_actor(
        etab,
        u,
        r,
        &EncaisserBody {
            foyer_id: f.foyer,
            moyen: "cheque".into(),
            montant_centimes: regle,
            recu_le: None,
            reference: None,
            payeur_libelle: None,
            imputations: None,
            cle_idempotence: None,
        },
    )
    .await
    .unwrap();
    f
}

async fn facture_a_venir(ent: &PgEnt, etab: Uuid, foyer: Uuid, total: i64) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at) VALUES ($1,$2,$3,$4,'Pièce à venir','emise',$5, now())")
        .bind(id)
        .bind(etab)
        .bind(foyer)
        .bind(format!("CC-{}", &id.simple().to_string()[..10]))
        .bind(total)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

async fn avoir(ent: &PgEnt, etab: Uuid, foyer: Uuid, total: i64) -> Uuid {
    let pool = ent.pool_verif();
    let (eleve,): (Uuid,) =
        sqlx::query_as("SELECT eleve_id FROM ent_eleve_lien WHERE foyer_id = $1")
            .bind(foyer)
            .fetch_one(pool)
            .await
            .unwrap();
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, type_piece, total_centimes) VALUES ($1,$2,$3,$4,'Avoir','brouillon','avoir',$5)")
        .bind(id)
        .bind(etab)
        .bind(foyer)
        .bind(format!("AV{}", &id.simple().to_string()[..9]))
        .bind(-total)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite, montant_unitaire_centimes, categorie) VALUES ($1,$2,$3,$4,'Scolarité',1,$5,'scolarite')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .bind(-total)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', emise_at = now() WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    id
}

/// Le payeur impute tout ce qu'il peut de son crédit ; rend l'encaissement écrit.
async fn imputer(ent: &PgEnt, c: &LaboCast, credit: Uuid, facture: Uuid) -> Uuid {
    ent.imputer_credit_famille(
        c.etablissement_id,
        c.parent_lea.user_id,
        PARENT,
        credit,
        &ImputerCreditBody {
            facture_id: facture,
            montant_centimes: None,
        },
    )
    .await
    .unwrap();
    let (enc,): (Uuid,) = sqlx::query_as(
        "SELECT encaissement_id FROM ent_pay_credit_mouvement WHERE credit_id = $1 AND type = 'imputation'",
    )
    .bind(credit)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    enc
}

async fn credit_du_foyer(ent: &PgEnt, c: &LaboCast, foyer: Uuid) -> CreditDto {
    let (u, r) = compta(c);
    ent.credits_for_actor(c.etablissement_id, u, r, Some(foyer), true)
        .await
        .unwrap()
        .remove(0)
}

async fn deductibles(ent: &PgEnt, c: &LaboCast, foyer: Uuid) -> usize {
    let (u, r) = compta(c);
    ent.credits_deductibles_for_actor(c.etablissement_id, u, r)
        .await
        .unwrap()
        .iter()
        .filter(|x| x.foyer_id == foyer)
        .count()
}

/// Facture de 100 € réglée par chèque, puis prélevée quand même : le constat direct crédite le foyer de 100 €.
async fn prelevement_en_trop(ent: &PgEnt, c: &LaboCast) -> (Famille, Uuid) {
    let etab = c.etablissement_id;
    let (u, r) = compta(c);
    let f = foyer_regle(ent, c, 10_000, 10_000).await;
    let jour = aujourd_hui() - Duration::days(1);
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_sepa_prelevement (id, etablissement_id, mandat_id, facture_id, foyer_id, montant_centimes, date_execution, end_to_end_id, statut) VALUES ($1,$2,$3,$4,$5,10000,$6,$7,'exporte')")
        .bind(id)
        .bind(etab)
        .bind(f.mandat)
        .bind(f.facture)
        .bind(f.foyer)
        .bind(jour)
        .bind(format!("CC-{}", &id.simple().to_string()[..16]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let rap = ent
        .constater_execution_for_actor(
            etab,
            u,
            r,
            &ent_types::finances::ExecutionBody {
                date_execution: jour,
            },
        )
        .await
        .unwrap();
    assert_eq!(rap.executes, 1);
    (f, id)
}

#[tokio::test]
async fn un_credit_repris_au_registre_n_est_plus_deductible() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    // Trop-perçu et avoir proposés à la déduction, puis repris au registre : plus proposés.
    let f = foyer_regle(&ent, &c, 5_000, 8_000).await;
    avoir(&ent, etab, f.foyer, 2_000).await;
    facture_a_venir(&ent, etab, f.foyer, 10_000).await;
    let avant: Vec<_> = ent
        .credits_deductibles_for_actor(etab, u, r)
        .await
        .unwrap()
        .into_iter()
        .filter(|x| x.foyer_id == f.foyer)
        .collect();
    assert_eq!(avant.len(), 2, "{avant:?}");
    ent.ouvrir_credits_for_actor(etab, u, r).await.unwrap();
    assert_eq!(deductibles(&ent, &c, f.foyer).await, 0);
    // Demandé en remboursement (reste nul) : la pièce garde son montant libre, elle ne revient pas pour autant.
    for credit in ent
        .credits_for_actor(etab, u, r, Some(f.foyer), true)
        .await
        .unwrap()
    {
        ent.demander_remboursement_for_actor(
            etab,
            u,
            r,
            credit.id,
            &DemanderRemboursementBody {
                mode: "cheque".into(),
                montant_centimes: None,
            },
        )
        .await
        .unwrap();
    }
    assert_eq!(deductibles(&ent, &c, f.foyer).await, 0);
    let perimee = DeductionsBody {
        deductions: avant
            .iter()
            .map(|x| DeductionChoisie {
                piece: x.piece.clone(),
                piece_id: x.piece_id,
                facture_id: x.facture_id,
            })
            .collect(),
    };
    assert!(ent
        .deduire_credits_for_actor(etab, u, r, &perimee)
        .await
        .is_err());

    // Ordre inverse : déduit en partie d'abord, le registre n'ouvre que le reste.
    let g = foyer_regle(&ent, &c, 5_000, 8_000).await;
    facture_a_venir(&ent, etab, g.foyer, 1_000).await;
    let choix = ent
        .credits_deductibles_for_actor(etab, u, r)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.foyer_id == g.foyer)
        .expect("trop-perçu déductible");
    ent.deduire_credits_for_actor(
        etab,
        u,
        r,
        &DeductionsBody {
            deductions: vec![DeductionChoisie {
                piece: choix.piece,
                piece_id: choix.piece_id,
                facture_id: choix.facture_id,
            }],
        },
    )
    .await
    .unwrap();
    ent.ouvrir_credits_for_actor(etab, u, r).await.unwrap();
    assert_eq!(
        credit_du_foyer(&ent, &c, g.foyer).await.reste_centimes,
        2_000
    );
}

/// Seule l'imputation d'un trop-perçu de règlement écrit en trésorerie.
#[tokio::test]
async fn imputer_un_credit_ne_cree_pas_d_argent() {
    use crate::tests_paie_rh1::{donner, SEC};
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);

    let trop = foyer_regle(&ent, &c, 5_000, 8_000).await;
    let av = foyer_regle(&ent, &c, 5_000, 5_000).await;
    avoir(&ent, etab, av.foyer, 3_000).await;
    let main = foyer_regle(&ent, &c, 5_000, 5_000).await;
    let caution = ent
        .creer_credit_for_actor(
            etab,
            u,
            r,
            &CreerCreditBody {
                foyer_id: main.foyer,
                origine: "caution".into(),
                montant_centimes: 3_000,
                motif: "Caution rendue".into(),
            },
        )
        .await
        .unwrap();
    crate::tests_paiements_securite_643::valider_credit_manuel(&ent, &c, caution.id, u).await;
    let (prel, _) = prelevement_en_trop(&ent, &c).await;
    ent.ouvrir_credits_for_actor(etab, u, r).await.unwrap();

    let mut encaissements = Vec::new();
    for (foyer, credit) in [
        (trop.foyer, credit_du_foyer(&ent, &c, trop.foyer).await.id),
        (av.foyer, credit_du_foyer(&ent, &c, av.foyer).await.id),
        (prel.foyer, credit_du_foyer(&ent, &c, prel.foyer).await.id),
        (main.foyer, caution.id),
    ] {
        let facture = facture_a_venir(&ent, etab, foyer, 3_000).await;
        encaissements.push(imputer(&ent, &c, credit, facture).await);
    }

    let sec = c.administratif.user_id;
    donner(
        &ent,
        etab,
        sec,
        &[
            "comptabilite.parametrer",
            "comptabilite.saisir",
            "comptabilite.lire",
        ],
    )
    .await;
    let jour = aujourd_hui();
    ent.cg_creer_entite_a(
        etab,
        sec,
        SEC,
        &ent_types::comptabilite::CreerEntiteBody {
            raison_sociale: "OGEC de test".into(),
            siren: None,
            regime: None,
            seuil_double_validation_centimes: None,
        },
        chrono::Utc::now(),
    )
    .await
    .unwrap();
    let annee = jour.format("%Y").to_string().parse::<i32>().unwrap();
    ent.cg_ouvrir_exercice_a(
        etab,
        sec,
        SEC,
        &ent_types::comptabilite::OuvrirExerciceBody {
            du: d(annee, 1, 1),
            au: d(annee, 12, 31),
        },
        chrono::Utc::now(),
    )
    .await
    .unwrap();
    let rap = ent
        .cg_comptabiliser_finances_a(
            etab,
            sec,
            SEC,
            &ent_types::comptabilite::ComptabiliserFinancesBody {
                du: jour - Duration::days(2),
                au: jour + Duration::days(2),
            },
            chrono::Utc::now(),
        )
        .await
        .unwrap();
    let mut ecritures = Vec::new();
    for &enc in &encaissements {
        ecritures.push(
            compter(
                &ent,
                "SELECT count(*) FROM ent_cg_ecriture WHERE origine_type LIKE 'encaissement%' AND origine_id = $1",
                enc,
            )
            .await,
        );
    }
    // Trop-perçu, avoir, prélèvement en trop, caution.
    assert_eq!(ecritures, vec![1, 0, 0, 0], "{rap:?}");
    assert_eq!(
        rap.refuses
            .iter()
            .filter(|x| x.motif.contains("saisi à la main"))
            .count(),
        1,
        "{rap:?}"
    );
    // CG0 : l'export de facturation ne compte en trésorerie que le trop-perçu, pas les autres imputations.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_fac_encaissement SET encaisse_at = now() - interval '1 day' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (du, dr) = crate::tests_paiements_p3::direction(&c);
    let hier = aujourd_hui() - Duration::days(1);
    ent.exporter_comptabilite_for_actor(
        etab,
        du,
        dr,
        &ent_types::finances::ExportComptableBody {
            debut: hier - Duration::days(5),
            fin: hier,
        },
    )
    .await
    .unwrap();
    let mut exportes = Vec::new();
    for &enc in &encaissements {
        exportes.push(compter(&ent, "SELECT count(*) FROM ent_fin_export_piece WHERE piece_type = 'encaissement' AND piece_id = $1", enc).await);
    }
    assert_eq!(exportes, vec![1, 0, 0, 0]);
}

#[tokio::test]
async fn un_prelevement_retourne_rouvre_la_facture_payee_par_son_trop_percu() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (f, prelevement) = prelevement_en_trop(&ent, &c).await;
    // Constat direct : l'excédent est un crédit du foyer.
    let credit = credit_du_foyer(&ent, &c, f.foyer).await;
    assert_eq!(credit.reste_centimes, 10_000);
    let autre = facture_a_venir(&ent, etab, f.foyer, 10_000).await;
    imputer(&ent, &c, credit.id, autre).await;

    ent.enregistrer_rtransaction_for_actor(
        etab,
        u,
        r,
        &EnregistrerRtransactionBody {
            type_rtransaction: "return".into(),
            prelevement_id: prelevement,
            code: "AM04".into(),
            recue_le: None,
            motif: None,
        },
    )
    .await
    .unwrap();

    let (statut,): (String,) = sqlx::query_as("SELECT statut FROM ent_fac_facture WHERE id = $1")
        .bind(autre)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(statut, "emise", "l'autre facture se rouvre");
    assert_eq!(
        compter(
            &ent,
            "SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fac_encaissement WHERE facture_id = $1",
            autre
        )
        .await,
        0
    );
    let compte = ent
        .compte_foyer_for_actor(etab, u, r, f.foyer)
        .await
        .unwrap();
    assert_eq!((compte.solde_centimes, compte.credit_centimes), (10_000, 0));
}
