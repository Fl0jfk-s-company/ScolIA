//! Socle 25, corrections de la revue de sécurité de la PR 643 (2026-12-24) : séparation des rôles du remboursement, mandat du
//! demandeur et IBAN figé à la validation, plan d'apurement (dette à la signature, factures couvertes), plafond d'espèces sur le
//! total saisi dans la journée. Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::finances::aujourd_hui;
use crate::tests_paiements_p3::{annee_alea, compta, d, direction, famille, labo, PARENT};
use chrono::Duration;
use ent_auth::Action;
use ent_types::paiements_plans::{ProposerPlanBody, SignerPlanBody};
use ent_types::paiements_recouvrement::*;
use ent_types::paiements_reglement::{EncaisserBody, ImputationDemandee};
use uuid::Uuid;

fn est_conflit<T>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::ConflitDossier(_) | EntDbError::ConflitDossierDetail(_)))
}

fn cheque_ou_virement(mode: &str) -> DemanderRemboursementBody {
    DemanderRemboursementBody { mode: mode.into(), montant_centimes: None }
}

/// Qui peut créer un crédit à la main **et** valider un remboursement (`facturation.gerer` et `facturation.exporter`).
async fn gerants_valideurs(ent: &PgEnt, c: &LaboCast) -> Vec<(Uuid, &'static str)> {
    let mut v = Vec::new();
    for p in [compta(c), direction(c)] {
        let gerer = ent.a_action_etablissement(c.etablissement_id, p.0, p.1, Action::FacturationGerer).await.unwrap();
        let exporter = ent.a_action_etablissement(c.etablissement_id, p.0, p.1, Action::FacturationExporter).await.unwrap();
        if gerer && exporter {
            v.push(p);
        }
    }
    v
}

/// Point 1 : celui qui a saisi le crédit à la main ne valide pas le remboursement que la famille en demande ; une autre personne le peut.
#[tokio::test]
async fn le_createur_d_un_credit_manuel_ne_valide_pas_son_remboursement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let lea = c.parent_lea.user_id;
    let f = famille(&ent, &c, lea, &[(1, 5_000, d(annee_alea(), 3, 5))]).await;
    let gv = gerants_valideurs(&ent, &c).await;
    let Some(&(cu, cr)) = gv.first() else { return };
    let credit = ent
        .creer_credit_for_actor(
            etab,
            cu,
            cr,
            &CreerCreditBody { foyer_id: f.foyer, origine: "caution".into(), montant_centimes: 3_000, motif: "Caution restituée".into() },
        )
        .await
        .unwrap();
    let dem = ent.demander_remboursement_famille(etab, lea, PARENT, credit.id, &cheque_ou_virement("cheque")).await.unwrap();
    assert!(
        est_conflit(ent.valider_remboursement_for_actor(etab, cu, cr, dem.id).await),
        "le créateur du crédit ne valide pas"
    );
    if let Some(&(vu, vr)) = gv.iter().find(|p| p.0 != cu) {
        let v = ent.valider_remboursement_for_actor(etab, vu, vr, dem.id).await.unwrap();
        assert_eq!(v.statut, "valide");
    }
    // Les montants sont au journal financier : création du crédit et demande de remboursement.
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_journal WHERE etablissement_id = $1 AND foyer_id = $2
            AND action IN ('credit.creer', 'remboursement.demander') AND montant_centimes = 3000",
    )
    .bind(etab)
    .bind(f.foyer)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 2, "montant journalisé");
}

/// Point 2 : le virement part sur le mandat du demandeur, jamais sur celui d'un autre payeur ; l'IBAN est figé à la validation.
#[tokio::test]
async fn le_virement_part_sur_le_mandat_du_demandeur_et_l_iban_est_fige() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let lea = c.parent_lea.user_id;
    let (gu, gr) = compta(&c);
    let f = famille(&ent, &c, lea, &[(1, 5_000, d(annee_alea(), 3, 5))]).await;
    let gv = gerants_valideurs(&ent, &c).await;
    let Some(&(cu, cr)) = gv.first() else { return };
    let credit = ent
        .creer_credit_for_actor(
            etab,
            gu,
            gr,
            &CreerCreditBody { foyer_id: f.foyer, origine: "caution".into(), montant_centimes: 4_000, motif: "Caution restituée".into() },
        )
        .await
        .unwrap();
    // Le seul mandat actif du foyer est celui d'un autre payeur : la demande de Léa est refusée.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET payeur_user_id = $2 WHERE id = $1")
        .bind(f.mandat)
        .bind(cu)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        est_conflit(ent.demander_remboursement_famille(etab, lea, PARENT, credit.id, &cheque_ou_virement("virement")).await),
        "mandat d'un autre payeur"
    );
    // Le mandat de Léa : la demande passe, et le valideur voit le titulaire du compte.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET payeur_user_id = $2 WHERE id = $1")
        .bind(f.mandat)
        .bind(lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let dem = ent
        .demander_remboursement_famille(etab, lea, PARENT, credit.id, &cheque_ou_virement("virement"))
        .await
        .unwrap();
    let valideur = gv.iter().find(|p| p.0 != gu).copied().unwrap_or((cu, cr));
    // Créé par `gu` (compta) : le valideur est une autre personne si possible ; sinon le test s'arrête là.
    if valideur.0 == gu {
        return;
    }
    let vu = ent.remboursements_for_actor(etab, valideur.0, valideur.1, None).await.unwrap();
    let vue = vu.iter().find(|x| x.id == dem.id).expect("remboursement visible");
    assert_eq!(vue.titulaire_mandat.as_deref(), Some("Élodie Dupont"));
    let v = ent.valider_remboursement_for_actor(etab, valideur.0, valideur.1, dem.id).await.unwrap();
    assert_eq!(v.statut, "valide");
    // L'IBAN change après la validation : la remise est bloquée.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET iban_empreinte = 'autre-iban', version = version + 1 WHERE id = $1")
        .bind(f.mandat)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        est_conflit(
            ent.remettre_remboursement_for_actor(etab, valideur.0, valideur.1, dem.id, &RemettreRemboursementBody { reference: "VIR 1".into() })
                .await
        ),
        "IBAN changé depuis la validation"
    );
}

/// Point 3 : la dette est recalculée à la signature, et le plan ne se solde pas avec le paiement d'une facture postérieure.
#[tokio::test]
async fn le_plan_se_signe_sur_la_dette_actuelle_et_ne_compte_que_ses_factures() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let lea = c.parent_lea.user_id;
    let (gu, gr) = compta(&c);
    let corps = |foyer: Uuid, montant: i64, imputations: Option<Vec<ImputationDemandee>>| EncaisserBody {
        foyer_id: foyer,
        moyen: "cheque".into(),
        montant_centimes: montant,
        recu_le: None,
        reference: None,
        payeur_libelle: None,
        imputations,
        cle_idempotence: None,
    };
    let propose = |foyer: Uuid| ProposerPlanBody { foyer_id: foyer, nb_echeances: 2, premiere_echeance: aujourd_hui() + Duration::days(30) };

    // a) Un paiement reçu entre la proposition et la signature : la signature est refusée.
    let a = famille(&ent, &c, lea, &[(1, 20_000, aujourd_hui() - Duration::days(10))]).await;
    let plan = ent.proposer_plan_for_actor(etab, gu, gr, &propose(a.foyer)).await.unwrap();
    ent.encaisser_for_actor(etab, gu, gr, &corps(a.foyer, 15_000, None)).await.unwrap();
    assert!(
        est_conflit(ent.signer_plan_famille(etab, lea, PARENT, plan.id, &SignerPlanBody { texte_sha256: plan.texte_sha256.clone() }).await),
        "dette baissée depuis la proposition"
    );

    // b) Un plan signé n'est pas soldé par le règlement d'une facture émise après lui.
    let b = famille(&ent, &c, lea, &[(1, 20_000, aujourd_hui() - Duration::days(10))]).await;
    let plan = ent.proposer_plan_for_actor(etab, gu, gr, &propose(b.foyer)).await.unwrap();
    ent.signer_plan_famille(etab, lea, PARENT, plan.id, &SignerPlanBody { texte_sha256: plan.texte_sha256.clone() })
        .await
        .unwrap();
    let nouvelle = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at) VALUES ($1,$2,$3,$4,'Cantine','emise',25000, now())")
        .bind(nouvelle)
        .bind(etab)
        .bind(b.foyer)
        .bind(format!("F3-{}", &nouvelle.simple().to_string()[..10]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.encaisser_for_actor(
        etab,
        gu,
        gr,
        &corps(b.foyer, 25_000, Some(vec![ImputationDemandee { facture_id: nouvelle, montant_centimes: 25_000 }])),
    )
    .await
    .unwrap();
    let rap = ent.evaluer_plans(etab, gu, gr, aujourd_hui()).await.unwrap();
    assert!(!rap.termines.contains(&plan.id), "la facture postérieure n'apure pas la dette du plan");
}

/// Point 4 : le plafond de 1 000 € en espèces porte aussi sur le total saisi aujourd'hui, quelles que soient les dates déclarées.
#[tokio::test]
async fn le_plafond_d_especes_compte_le_total_saisi_dans_la_journee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 5_000, d(annee_alea(), 3, 5))]).await;
    let especes = |jours: i64| EncaisserBody {
        foyer_id: f.foyer,
        moyen: "especes".into(),
        montant_centimes: 60_000,
        recu_le: Some(aujourd_hui() - Duration::days(jours)),
        reference: None,
        payeur_libelle: None,
        imputations: None,
        cle_idempotence: None,
    };
    ent.encaisser_for_actor(etab, gu, gr, &especes(3)).await.unwrap();
    assert!(
        matches!(ent.encaisser_for_actor(etab, gu, gr, &especes(4)).await, Err(EntDbError::SaisieInvalide(_))),
        "600 € + 600 € saisis le même jour sous deux dates passées"
    );
}
