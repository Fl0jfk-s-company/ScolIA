//! Une année entière de facturation d'une famille, rejouée par les services métier : contrat, prélèvements exécutés et rejetés,
//! paiements partiels, relances, plan d'apurement, avoir, trop-perçu puis remboursement. Après **chaque** étape, le compte du foyer
//! est relu côté établissement et côté famille : les deux vues doivent être identiques, aucune facture n'est trop payée, chaque
//! règlement est imputé en entier ou resté au crédit, et les montants attendus (calculés à la main) sont exacts.
//! Sans `ENT_DATABASE_URL` : ignoré en local et **en échec en CI**.

use super::*;
use crate::finances::aujourd_hui;
use crate::tests_paiements_contre_revue::rembourser;
use crate::tests_paiements_p3::{
    annee_alea, compta, couple_n3, creancier_pret, d, famille, labo, midi, Famille, PARENT,
};
use chrono::{Duration, NaiveDate};
use ent_types::finances::{AvoirBody, CompteFoyerDto, ConsommationBody, EmissionBody, RelanceDto};
use ent_types::finances_grilles::ArticleDepuisModeleBody;
use ent_types::paiements_plans::{ProposerPlanBody, SignerPlanBody};
use ent_types::paiements_prelevements::{PreparerLotBody, RemettreLotBody, RemiseCourrierBody};
use ent_types::paiements_reglement::EncaisserBody;
use ent_types::paiements_rtransactions::EnregistrerRtransactionBody;
use uuid::Uuid;

const IBAN_CRED: &str = "FR14 2004 1010 0505 0001 3M02 606";

/// Compte du foyer lu par la comptabilité puis par le payeur : les deux vues disent la même chose (hors brouillons).
async fn deux_vues(
    ent: &PgEnt,
    c: &LaboCast,
    f: &Famille,
    payeur: Uuid,
    etape: &str,
) -> CompteFoyerDto {
    let etab = c.etablissement_id;
    let (gu, gr) = compta(c);
    let etab_vue = ent
        .compte_foyer_for_actor(etab, gu, gr, f.foyer)
        .await
        .unwrap_or_else(|e| panic!("{etape} : compte établissement : {e:?}"));
    let famille_vue = ent
        .espace_finances_famille(etab, payeur)
        .await
        .unwrap_or_else(|e| panic!("{etape} : compte famille : {e:?}"))
        .comptes
        .into_iter()
        .find(|v| v.foyer_id == f.foyer)
        .unwrap_or_else(|| panic!("{etape} : le payeur ne voit pas son compte"));
    assert_eq!(
        (etab_vue.solde_centimes, etab_vue.credit_centimes),
        (famille_vue.solde_centimes, famille_vue.credit_centimes),
        "{etape} : solde et crédit diffèrent entre la comptabilité et la famille"
    );
    let numeros = |v: &CompteFoyerDto| {
        let mut n: Vec<(String, i64)> = v
            .factures
            .iter()
            .filter(|x| x.statut != "brouillon")
            .map(|x| (x.numero.clone(), x.reste_centimes))
            .collect();
        n.sort();
        n
    };
    assert_eq!(
        numeros(&etab_vue),
        numeros(&famille_vue),
        "{etape} : les restes par facture diffèrent entre les deux vues"
    );
    etab_vue
}

/// Invariants de comptabilité du foyer, indépendants des montants attendus.
async fn invariants(ent: &PgEnt, f: &Famille, etape: &str, avant_remboursement: bool) {
    let pool = ent.pool_verif();
    // Aucune facture n'est payée au-delà de son total (encaissements nets + avoirs imputés).
    let trop_payees: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT f.numero, f.total_centimes::BIGINT,
                (coalesce((SELECT sum(e.montant_centimes) FROM ent_fac_encaissement e WHERE e.facture_id = f.id), 0)
               + coalesce((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x WHERE x.facture_id = f.id AND x.piece = 'avoir'), 0))::BIGINT
           FROM ent_fac_facture f
          WHERE f.foyer_id = $1 AND f.type_piece = 'facture' AND f.statut <> 'brouillon'
            AND (coalesce((SELECT sum(e.montant_centimes) FROM ent_fac_encaissement e WHERE e.facture_id = f.id), 0)
               + coalesce((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x WHERE x.facture_id = f.id AND x.piece = 'avoir'), 0)) NOT BETWEEN 0 AND f.total_centimes",
    )
    .bind(f.foyer)
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(
        trop_payees.is_empty(),
        "{etape} : facture payée au-delà de son total ou en négatif : {trop_payees:?}"
    );
    // Un règlement non annulé est imputé en entier ou resté au crédit : montant = imputations + non imputé (+ crédit réservé).
    if avant_remboursement {
        let ecarts: Vec<(Uuid, i64, i64, i64)> = sqlx::query_as(
            "SELECT r.id, r.montant_centimes, coalesce((SELECT sum(e.montant_centimes) FROM ent_fac_encaissement e WHERE e.reglement_id = r.id), 0)::BIGINT,
                    r.non_impute_centimes
               FROM ent_fin_reglement r
              WHERE r.foyer_id = $1
                AND NOT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a WHERE a.reglement_id = r.id)
                AND r.montant_centimes <> coalesce((SELECT sum(e.montant_centimes) FROM ent_fac_encaissement e WHERE e.reglement_id = r.id), 0) + r.non_impute_centimes",
        )
        .bind(f.foyer)
        .fetch_all(pool)
        .await
        .unwrap();
        assert!(
            ecarts.is_empty(),
            "{etape} : règlement ni imputé ni resté au crédit : {ecarts:?}"
        );
    }
}

async fn verifier(
    ent: &PgEnt,
    c: &LaboCast,
    f: &Famille,
    payeur: Uuid,
    etape: &str,
    attendu: (i64, i64),
    avant_remboursement: bool,
) {
    let v = deux_vues(ent, c, f, payeur, etape).await;
    invariants(ent, f, etape, avant_remboursement).await;
    assert_eq!(
        (v.solde_centimes, v.credit_centimes),
        attendu,
        "{etape} : (solde, crédit) attendu {attendu:?}"
    );
}

/// Pré-notification (une seule pour les échéances à venir) puis lot du mois, validé, fichier et remise : renvoie (lot, prélèvement).
async fn monter_lot(
    ent: &PgEnt,
    c: &LaboCast,
    f: &Famille,
    an: i32,
    mois: u32,
    jour: NaiveDate,
    prenotifier: bool,
) -> (Uuid, Uuid) {
    let etab = c.etablissement_id;
    let (_, (vu, vr)) = couple_n3(ent, c).await;
    let (gu, gr) = compta(c);
    let maintenant = midi(jour);
    if prenotifier {
        ent.preparer_prenotifications(etab, gu, gr, Some(f.foyer), jour, maintenant)
            .await
            .unwrap();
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
                    reference: "LRAR année".into(),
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
                mois: format!("{an}-{mois:02}"),
                serie: None,
                exclure_foyers: vec![],
            },
            jour,
            maintenant,
        )
        .await
        .unwrap();
    assert_eq!(
        lot.lot.nb_lignes, 1,
        "lot du mois {mois} : {:?}",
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
            reference: Some("dépôt année".into()),
            depose_le: None,
        },
        jour,
        maintenant,
    )
    .await
    .unwrap();
    let (p,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fac_sepa_prelevement WHERE lot_id = $1 AND foyer_id = $2",
    )
    .bind(lot.lot.id)
    .bind(f.foyer)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    (lot.lot.id, p)
}

fn cheque(foyer: Uuid, montant: i64) -> EncaisserBody {
    EncaisserBody {
        foyer_id: foyer,
        moyen: "cheque".into(),
        montant_centimes: montant,
        recu_le: None,
        reference: None,
        payeur_libelle: None,
        imputations: None,
        cle_idempotence: Some(Uuid::new_v4().to_string()),
    }
}

/// Facture B : deux échéances de 450 € déjà échues, en plus du contrat prélevé (facture A de 2 × 300 €).
async fn facture_en_retard(ent: &PgEnt, c: &LaboCast, f: &Famille) -> Uuid {
    let etab = c.etablissement_id;
    let pool = ent.pool_verif();
    let facture = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at) VALUES ($1,$2,$3,$4,'Restauration et activités','emise',90000, now() - interval '120 days')")
        .bind(facture)
        .bind(etab)
        .bind(f.foyer)
        .bind(format!("F3-B{}", &facture.simple().to_string()[..9]))
        .execute(pool)
        .await
        .unwrap();
    for (rang, jours) in [(1, 100), (2, 60)] {
        sqlx::query("INSERT INTO ent_fac_echeance (id, etablissement_id, facture_id, rang, libelle, montant_centimes, date_echeance) VALUES ($1,$2,$3,$4,$5,45000,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(facture)
            .bind(rang)
            .bind(format!("Échéance {rang}"))
            .bind(aujourd_hui() - Duration::days(jours))
            .execute(pool)
            .await
            .unwrap();
    }
    facture
}

async fn relances_du_foyer(ent: &PgEnt, c: &LaboCast, f: &Famille) -> Vec<RelanceDto> {
    let (gu, gr) = compta(c);
    ent.relances_for_actor(c.etablissement_id, gu, gr, None)
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.foyer_id == f.foyer)
        .collect()
}

#[tokio::test]
async fn une_annee_de_facturation_garde_des_soldes_justes_a_chaque_etape() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let ((_, _), (vu, vr)) = couple_n3(&ent, &c).await;
    let lea = c.parent_lea.user_id;
    let an = annee_alea();
    creancier_pret(&ent, &c, IBAN_CRED).await;

    // 0. Le contrat : facture A de 600 € en deux échéances de 300 € (mars et avril), prélevées. Facture B : 900 € échus ; facture C : 500 €.
    let f = famille(
        &ent,
        &c,
        lea,
        &[(1, 30_000, d(an, 3, 5)), (2, 30_000, d(an, 4, 5))],
    )
    .await;
    let b = facture_en_retard(&ent, &c, &f).await;
    // Facture C : 500 € de contribution facturés par le moteur (ligne, article), émise ; c'est elle qui recevra l'avoir.
    let eleve: Uuid =
        sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_lien WHERE foyer_id = $1 LIMIT 1")
            .bind(f.foyer)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let article = ent
        .article_depuis_modele_for_actor(
            etab,
            gu,
            gr,
            &ArticleDepuisModeleBody {
                modele_code: "CONTRIBUTION".into(),
                code: Some(format!(
                    "AN-{}",
                    Uuid::new_v4().simple().to_string()[..8].to_uppercase()
                )),
                libelle: None,
                compte_produit: None,
            },
        )
        .await
        .unwrap();
    let conso = ent
        .facturer_consommation_for_actor(
            etab,
            gu,
            gr,
            &ConsommationBody {
                source: format!("annee:{}", Uuid::new_v4()),
                eleve_id: eleve,
                article_id: article.id,
                libelle: "Contribution familiale".into(),
                quantite: 1,
                montant_unitaire_centimes: 50_000,
                periode_debut: Some(aujourd_hui() - Duration::days(120)),
                periode_fin: Some(aujourd_hui() - Duration::days(90)),
            },
        )
        .await
        .unwrap();
    let facture_c = conso.factures[0];
    ent.emettre_for_actor(
        etab,
        gu,
        gr,
        &EmissionBody {
            factures: vec![facture_c],
        },
    )
    .await
    .unwrap();
    verifier(&ent, &c, &f, lea, "0. facturation", (200_000, 0), true).await;

    // 1. Mars : prélèvement exécuté (constaté sans relevé à J+9) : 300 € de moins à payer.
    let jour_mars = d(an, 2, 10);
    let (lot_mars, _) = monter_lot(&ent, &c, &f, an, 3, jour_mars, true).await;
    verifier(
        &ent,
        &c,
        &f,
        lea,
        "1a. lot de mars remis, pas encore exécuté",
        (200_000, 0),
        true,
    )
    .await;
    let exec = ent
        .constater_lot(etab, vu, vr, lot_mars, jour_mars + Duration::days(40))
        .await
        .unwrap();
    assert_eq!((exec.executes, exec.montant_centimes), (1, 30_000));
    verifier(&ent, &c, &f, lea, "1b. mars exécuté", (170_000, 0), true).await;

    // 2. Avril : le prélèvement est rejeté (AM04) : rien n'a été encaissé, l'échéance est rouverte, le solde ne bouge pas.
    let jour_avril = d(an, 3, 10);
    let (_, p_avril) = monter_lot(&ent, &c, &f, an, 4, jour_avril, false).await;
    ent.enregistrer_rtransaction(
        etab,
        gu,
        gr,
        &EnregistrerRtransactionBody {
            type_rtransaction: "reject".into(),
            prelevement_id: p_avril,
            code: "AM04".into(),
            recue_le: None,
            motif: None,
        },
        jour_avril + Duration::days(1),
    )
    .await
    .unwrap();
    verifier(&ent, &c, &f, lea, "2. avril rejeté", (170_000, 0), true).await;

    // 3. Paiement partiel par chèque : 400 € de moins à payer, sur les plus anciennes pièces.
    ent.encaisser_for_actor(etab, gu, gr, &cheque(f.foyer, 40_000))
        .await
        .unwrap();
    verifier(
        &ent,
        &c,
        &f,
        lea,
        "3. chèque partiel de 400 €",
        (130_000, 0),
        true,
    )
    .await;

    // 4. Relances : la facture échue est relancée pour ce qu'elle doit, jamais plus que son reste ; rien ne part sans confirmation.
    // Relues par la liste : un autre test du même établissement a pu les proposer juste avant.
    ent.proposer_relances_for_actor(etab, gu, gr).await.unwrap();
    let relances = relances_du_foyer(&ent, &c, &f).await;
    assert!(
        relances
            .iter()
            .any(|r| r.facture_id == b && r.statut == "proposee"),
        "la facture échue est relancée : {relances:?}"
    );
    for r in &relances {
        assert!(
            r.montant_du_centimes > 0 && r.montant_du_centimes <= 130_000,
            "relance : {r:?}"
        );
        assert_ne!(
            r.statut, "envoyee",
            "rien ne part sans confirmation : {r:?}"
        );
    }
    verifier(
        &ent,
        &c,
        &f,
        lea,
        "4. relances proposées",
        (130_000, 0),
        true,
    )
    .await;

    // 5. Plan d'apurement sur l'exigible, signé par le payeur : le solde ne change pas, les relances s'arrêtent.
    let plan = ent
        .proposer_plan_for_actor(
            etab,
            gu,
            gr,
            &ProposerPlanBody {
                foyer_id: f.foyer,
                nb_echeances: 4,
                premiere_echeance: aujourd_hui() + Duration::days(30),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        plan.echeances
            .iter()
            .map(|e| e.montant_centimes)
            .sum::<i64>(),
        plan.total_centimes,
        "les mensualités du plan somment son total"
    );
    assert!(
        plan.total_centimes > 0 && plan.total_centimes <= 130_000,
        "plan : {}",
        plan.total_centimes
    );
    ent.signer_plan_famille(
        etab,
        lea,
        PARENT,
        plan.id,
        &SignerPlanBody {
            texte_sha256: plan.texte_sha256.clone(),
        },
    )
    .await
    .unwrap();
    verifier(&ent, &c, &f, lea, "5. plan signé", (130_000, 0), true).await;
    // Plan en cours : aucune nouvelle relance, et celle qui attendait ne peut plus partir.
    ent.proposer_relances_for_actor(etab, gu, gr).await.unwrap();
    assert_eq!(
        relances_du_foyer(&ent, &c, &f).await.len(),
        relances.len(),
        "aucune relance nouvelle pendant le plan"
    );
    let en_attente = relances.iter().find(|r| r.facture_id == b).unwrap().id;
    assert!(
        matches!(
            ent.decider_relance_for_actor(etab, gu, gr, en_attente, true)
                .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "une relance ne part pas pendant un plan signé"
    );

    // 6. Avoir de 120 € (fratrie) sur la contribution : le solde baisse de 120 €.
    let avoir = ent
        .creer_avoir_for_actor(
            etab,
            gu,
            gr,
            facture_c,
            &AvoirBody {
                motif: "réduction fratrie".into(),
                montant_centimes: Some(12_000),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    ent.emettre_for_actor(
        etab,
        gu,
        gr,
        &EmissionBody {
            factures: vec![avoir.facture.id],
        },
    )
    .await
    .unwrap();
    verifier(&ent, &c, &f, lea, "6. avoir de 120 €", (118_000, 0), true).await;

    // 7. Trop-perçu : un chèque de 1 380 € pour 1 180 € dus soldent le compte et laissent 200 € au crédit de la famille.
    ent.encaisser_for_actor(etab, gu, gr, &cheque(f.foyer, 138_000))
        .await
        .unwrap();
    verifier(
        &ent,
        &c,
        &f,
        lea,
        "7. trop-perçu de 200 €",
        (0, 20_000),
        true,
    )
    .await;

    // 8. Remboursement du crédit (demande, validation, remise, exécution) : le crédit retombe à zéro, le solde reste nul.
    ent.ouvrir_credits_for_actor(etab, gu, gr).await.unwrap();
    let credit = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(credit.reste_centimes, 20_000);
    rembourser(&ent, &c, credit.id).await;
    verifier(&ent, &c, &f, lea, "8. crédit remboursé", (0, 0), false).await;

    // Bilan de l'année : 2 000 € facturés, 120 € d'avoir, donc 1 880 € encaissés net sur les factures ; rien n'est dû, rien n'est dû à la famille.
    let (encaisse,): (i64,) = sqlx::query_as(
        "SELECT coalesce(sum(e.montant_centimes), 0)::BIGINT FROM ent_fac_encaissement e JOIN ent_fac_facture fa ON fa.id = e.facture_id WHERE fa.foyer_id = $1",
    )
    .bind(f.foyer)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        encaisse,
        200_000 - 12_000,
        "bilan : encaissé net = facturé − avoirs"
    );
}
