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
    matches!(
        r,
        Err(EntDbError::ConflitDossier(_) | EntDbError::ConflitDossierDetail(_))
    )
}

fn cheque_ou_virement(mode: &str) -> DemanderRemboursementBody {
    DemanderRemboursementBody {
        mode: mode.into(),
        montant_centimes: None,
    }
}

/// Qui peut créer un crédit à la main **et** valider un remboursement (`facturation.gerer` et `facturation.exporter`).
pub(crate) async fn gerants_valideurs(ent: &PgEnt, c: &LaboCast) -> Vec<(Uuid, &'static str)> {
    let mut v = Vec::new();
    for p in [compta(c), direction(c)] {
        let gerer = ent
            .a_action_etablissement(c.etablissement_id, p.0, p.1, Action::FacturationGerer)
            .await
            .unwrap();
        let exporter = ent
            .a_action_etablissement(c.etablissement_id, p.0, p.1, Action::FacturationExporter)
            .await
            .unwrap();
        if gerer && exporter {
            v.push(p);
        }
    }
    v
}

/// Second regard (8101) : une personne qui exporte, autre que le créateur, valide le crédit saisi à la main.
pub(crate) async fn valider_credit_manuel(ent: &PgEnt, c: &LaboCast, credit: Uuid, createur: Uuid) {
    for p in crate::tests_paiements_p6a_p7::exporteurs(ent, c).await {
        if p.0 != createur {
            ent.valider_credit_for_actor(c.etablissement_id, p.0, p.1, credit)
                .await
                .expect("second regard");
            return;
        }
    }
    panic!("le jeu de labo doit avoir une seconde personne qui exporte la facturation");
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
            &CreerCreditBody {
                foyer_id: f.foyer,
                origine: "caution".into(),
                montant_centimes: 3_000,
                motif: "Caution restituée".into(),
            },
        )
        .await
        .unwrap();
    valider_credit_manuel(&ent, &c, credit.id, cu).await;
    let dem = ent
        .demander_remboursement_famille(etab, lea, PARENT, credit.id, &cheque_ou_virement("cheque"))
        .await
        .unwrap();
    assert!(
        est_conflit(
            ent.valider_remboursement_for_actor(etab, cu, cr, dem.id)
                .await
        ),
        "le créateur du crédit ne valide pas"
    );
    if let Some(&(vu, vr)) = gv.iter().find(|p| p.0 != cu) {
        let v = ent
            .valider_remboursement_for_actor(etab, vu, vr, dem.id)
            .await
            .unwrap();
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
            &CreerCreditBody {
                foyer_id: f.foyer,
                origine: "caution".into(),
                montant_centimes: 4_000,
                motif: "Caution restituée".into(),
            },
        )
        .await
        .unwrap();
    valider_credit_manuel(&ent, &c, credit.id, gu).await;
    // Le seul mandat actif du foyer est celui d'un autre payeur : la demande de Léa est refusée.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET payeur_user_id = $2 WHERE id = $1")
        .bind(f.mandat)
        .bind(cu)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        est_conflit(
            ent.demander_remboursement_famille(
                etab,
                lea,
                PARENT,
                credit.id,
                &cheque_ou_virement("virement")
            )
            .await
        ),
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
        .demander_remboursement_famille(
            etab,
            lea,
            PARENT,
            credit.id,
            &cheque_ou_virement("virement"),
        )
        .await
        .unwrap();
    let valideur = gv.iter().find(|p| p.0 != gu).copied().unwrap_or((cu, cr));
    // Créé par `gu` (compta) : le valideur est une autre personne si possible ; sinon le test s'arrête là.
    if valideur.0 == gu {
        return;
    }
    let vu = ent
        .remboursements_for_actor(etab, valideur.0, valideur.1, None)
        .await
        .unwrap();
    let vue = vu
        .iter()
        .find(|x| x.id == dem.id)
        .expect("remboursement visible");
    assert_eq!(vue.titulaire_mandat.as_deref(), Some("Élodie Dupont"));
    let v = ent
        .valider_remboursement_for_actor(etab, valideur.0, valideur.1, dem.id)
        .await
        .unwrap();
    assert_eq!(v.statut, "valide");
    // L'IBAN change après la validation : la remise est bloquée.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET iban_empreinte = 'autre-iban', version = version + 1 WHERE id = $1")
        .bind(f.mandat)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        est_conflit(
            ent.remettre_remboursement_for_actor(
                etab,
                valideur.0,
                valideur.1,
                dem.id,
                &RemettreRemboursementBody {
                    reference: "VIR 1".into()
                }
            )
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
    let corps =
        |foyer: Uuid, montant: i64, imputations: Option<Vec<ImputationDemandee>>| EncaisserBody {
            foyer_id: foyer,
            moyen: "cheque".into(),
            montant_centimes: montant,
            recu_le: None,
            reference: None,
            payeur_libelle: None,
            imputations,
            cle_idempotence: None,
        };
    let propose = |foyer: Uuid| ProposerPlanBody {
        foyer_id: foyer,
        nb_echeances: 2,
        premiere_echeance: aujourd_hui() + Duration::days(30),
    };

    // a) Un paiement reçu entre la proposition et la signature : la signature est refusée.
    let a = famille(
        &ent,
        &c,
        lea,
        &[(1, 20_000, aujourd_hui() - Duration::days(10))],
    )
    .await;
    let plan = ent
        .proposer_plan_for_actor(etab, gu, gr, &propose(a.foyer))
        .await
        .unwrap();
    ent.encaisser_for_actor(etab, gu, gr, &corps(a.foyer, 15_000, None))
        .await
        .unwrap();
    assert!(
        est_conflit(
            ent.signer_plan_famille(
                etab,
                lea,
                PARENT,
                plan.id,
                &SignerPlanBody {
                    texte_sha256: plan.texte_sha256.clone()
                }
            )
            .await
        ),
        "dette baissée depuis la proposition"
    );

    // b) Un plan signé n'est pas soldé par le règlement d'une facture émise après lui.
    let b = famille(
        &ent,
        &c,
        lea,
        &[(1, 20_000, aujourd_hui() - Duration::days(10))],
    )
    .await;
    let plan = ent
        .proposer_plan_for_actor(etab, gu, gr, &propose(b.foyer))
        .await
        .unwrap();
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
        &corps(
            b.foyer,
            25_000,
            Some(vec![ImputationDemandee {
                facture_id: nouvelle,
                montant_centimes: 25_000,
            }]),
        ),
    )
    .await
    .unwrap();
    let rap = ent
        .evaluer_plans(etab, gu, gr, aujourd_hui())
        .await
        .unwrap();
    assert!(
        !rap.termines.contains(&plan.id),
        "la facture postérieure n'apure pas la dette du plan"
    );
}

/// Point 4 : le plafond de 1 000 € en espèces porte aussi sur le total saisi aujourd'hui, quelles que soient les dates déclarées.
#[tokio::test]
async fn le_plafond_d_especes_compte_le_total_saisi_dans_la_journee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 5_000, d(annee_alea(), 3, 5))],
    )
    .await;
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
    ent.encaisser_for_actor(etab, gu, gr, &especes(3))
        .await
        .unwrap();
    assert!(
        matches!(
            ent.encaisser_for_actor(etab, gu, gr, &especes(4)).await,
            Err(EntDbError::SaisieInvalide(_))
        ),
        "600 € + 600 € saisis le même jour sous deux dates passées"
    );
}

pub(crate) async fn avis(ent: &PgEnt, etab: Uuid, user: Uuid, titre: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND titre = $3")
        .bind(etab)
        .bind(user)
        .bind(titre)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

/// R-P28 : un IBAN enregistré depuis moins de 30 jours demande deux personnes, 48 heures et un avis au payeur.
#[tokio::test]
async fn iban_recent_deux_personnes_48_heures_et_avis_au_payeur() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let lea = c.parent_lea.user_id;
    let (f, credit) = crate::tests_paiements_p6a_p7::credit_prepare(&ent, &c, 4_000).await;
    let gv = gerants_valideurs(&ent, &c).await;
    assert!(gv.len() >= 2, "comptabilité et direction");
    sqlx::query("UPDATE ent_fac_sepa_mandat SET payeur_user_id = $2, created_at = now() - interval '29 days' WHERE id = $1")
        .bind(f.mandat)
        .bind(lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let dem = ent
        .demander_remboursement_famille(etab, lea, PARENT, credit, &cheque_ou_virement("virement"))
        .await
        .unwrap();
    let vu = ent
        .remboursements_for_actor(etab, gv[0].0, gv[0].1, None)
        .await
        .unwrap();
    let vue = vu.iter().find(|x| x.id == dem.id).unwrap();
    assert!(vue.seconde_validation_requise);
    assert_eq!(vue.second_regard_motif.as_deref(), Some("iban_recent"));
    let titre = "Remboursement vers un nouveau compte bancaire";
    assert_eq!(avis(&ent, etab, lea, titre).await, 0);
    let v = ent
        .valider_remboursement_for_actor(etab, gv[0].0, gv[0].1, dem.id)
        .await
        .unwrap();
    assert_eq!(v.statut, "attente_seconde_validation");
    assert_eq!(
        avis(&ent, etab, lea, titre).await,
        1,
        "le payeur est prévenu dès la première validation"
    );
    assert!(
        est_conflit(
            ent.valider_remboursement_for_actor(etab, gv[0].0, gv[0].1, dem.id)
                .await
        ),
        "même personne"
    );
    let v = ent
        .valider_remboursement_for_actor(etab, gv[1].0, gv[1].1, dem.id)
        .await
        .unwrap();
    assert_eq!(v.statut, "valide");
    let remise = RemettreRemboursementBody {
        reference: "VIR 1".into(),
    };
    assert!(
        est_conflit(
            ent.remettre_remboursement_for_actor(etab, gv[0].0, gv[0].1, dem.id, &remise)
                .await
        ),
        "avant 48 heures"
    );
    sqlx::query("UPDATE ent_pay_remboursement SET remise_possible_le = now() - interval '1 minute' WHERE id = $1")
        .bind(dem.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r = ent
        .remettre_remboursement_for_actor(etab, gv[0].0, gv[0].1, dem.id, &remise)
        .await
        .unwrap();
    assert_eq!(r.statut, "remis");
}

/// Une somme découpée en petites demandes atteint le seuil comme si elle était demandée d'un coup.
#[tokio::test]
async fn le_seuil_de_seconde_validation_cumule_les_remboursements() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (vu, vr) = direction(&c);
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 5_000, d(annee_alea(), 3, 5))],
    )
    .await;
    sqlx::query(
        "INSERT INTO ent_fin_parametres (etablissement_id, lot_seuil_seconde_validation_centimes) VALUES ($1, 50000)
         ON CONFLICT (etablissement_id) DO UPDATE SET lot_seuil_seconde_validation_centimes = 50000",
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let credit = ent
        .creer_credit_for_actor(
            etab,
            gu,
            gr,
            &CreerCreditBody {
                foyer_id: f.foyer,
                origine: "caution".into(),
                montant_centimes: 90_000,
                motif: "Caution restituée".into(),
            },
        )
        .await
        .unwrap();
    valider_credit_manuel(&ent, &c, credit.id, gu).await;
    let demander = |m: i64| {
        let ent = &ent;
        async move {
            ent.demander_remboursement_for_actor(
                etab,
                gu,
                gr,
                credit.id,
                &DemanderRemboursementBody {
                    mode: "virement".into(),
                    montant_centimes: Some(m),
                },
            )
            .await
            .unwrap()
            .id
        }
    };
    let (un, deux) = (demander(30_000).await, demander(20_001).await);
    let v = ent
        .valider_remboursement_for_actor(etab, vu, vr, un)
        .await
        .unwrap();
    assert_eq!(
        (v.statut.as_str(), v.second_regard_motif),
        ("valide", None),
        "sous le seuil"
    );
    let v = ent
        .valider_remboursement_for_actor(etab, vu, vr, deux)
        .await
        .unwrap();
    assert_eq!(
        (v.statut.as_str(), v.second_regard_motif.as_deref()),
        ("attente_seconde_validation", Some("cumul"))
    );
}

/// Espèces : le payeur est prévenu d'une annulation ; passé le jour même, celui qui a encaissé n'annule plus seul.
#[tokio::test]
async fn annuler_des_especes_previent_le_payeur_et_demande_une_autre_personne_le_lendemain() {
    use ent_types::paiements_reglement::AnnulerReglementBody;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (au, ar) = direction(&c);
    let lea = c.parent_lea.user_id;
    let f = famille(&ent, &c, lea, &[(1, 5_000, d(annee_alea(), 3, 5))]).await;
    let corps = |moyen: &str| EncaisserBody {
        foyer_id: f.foyer,
        moyen: moyen.into(),
        montant_centimes: 1_000,
        recu_le: None,
        reference: None,
        payeur_libelle: None,
        imputations: None,
        cle_idempotence: None,
    };
    let erreur = AnnulerReglementBody {
        nature: "erreur_saisie".into(),
        motif: "saisi deux fois".into(),
    };
    let premier = ent
        .encaisser_for_actor(etab, gu, gr, &corps("especes"))
        .await
        .unwrap()
        .reglement_id;
    let ancien = ent
        .encaisser_for_actor(etab, gu, gr, &corps("especes"))
        .await
        .unwrap()
        .reglement_id;
    let cheque = ent
        .encaisser_for_actor(etab, gu, gr, &corps("cheque"))
        .await
        .unwrap()
        .reglement_id;
    for id in [ancien, cheque] {
        sqlx::query(
            "UPDATE ent_fin_reglement SET created_at = now() - interval '2 days' WHERE id = $1",
        )
        .bind(id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    ent.annuler_reglement_for_actor(etab, gu, gr, premier, &erreur)
        .await
        .expect("faute de frappe du jour");
    assert_eq!(avis(&ent, etab, lea, "Paiement annulé").await, 1);
    assert!(
        est_conflit(
            ent.annuler_reglement_for_actor(etab, gu, gr, ancien, &erreur)
                .await
        ),
        "même personne, un autre jour"
    );
    assert_eq!(
        avis(&ent, etab, lea, "Paiement annulé").await,
        1,
        "un refus ne prévient personne"
    );
    ent.annuler_reglement_for_actor(etab, au, ar, ancien, &erreur)
        .await
        .expect("une autre personne");
    ent.annuler_reglement_for_actor(etab, gu, gr, cheque, &erreur)
        .await
        .expect("un chèque laisse une trace bancaire");
    assert_eq!(avis(&ent, etab, lea, "Paiement annulé").await, 3);
}

/// Un relevé d'un compte inconnu se confirme une fois ; une opération à venir est refusée ; un rapprochement à la fois.
#[tokio::test]
async fn releve_compte_inconnu_dates_a_venir_et_rapprochement_unique() {
    use ent_types::paiements_banque::{ImporterReleveBody, RapprocherBody};
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    crate::tests_paiements_p3::creancier_pret(&ent, &c, "FR7630006000011234567890189").await;
    let seq = |n: u32| format!("{}", Uuid::new_v4().as_u128() % 90_000_000 + u128::from(n));
    let releve = |iban: &str, confirme: bool| {
        let contenu = crate::tests_paiements_p5::camt(
            &seq(1_000),
            "NOTPROVIDED",
            5_000,
            6_000,
            "F9999-000000",
            1_750,
        );
        let ancien = contenu
            .split("<IBAN>")
            .nth(1)
            .unwrap()
            .split("</IBAN>")
            .next()
            .unwrap()
            .to_string();
        ImporterReleveBody {
            format: "camt".into(),
            contenu: contenu.replace(&ancien, iban),
            profil_id: None,
            compte_confirme: confirme,
        }
    };
    let inconnu = "DE89370400440532013000";
    let objets = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_fin_releve WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    ent.importer_releve_for_actor(etab, gu, gr, &releve("FR7630006000011234567890189", false))
        .await
        .expect("compte du créancier");
    assert!(
        est_conflit(
            ent.importer_releve_for_actor(etab, gu, gr, &releve(inconnu, false))
                .await
        ),
        "compte inconnu"
    );
    assert_eq!(objets().await, 1);
    ent.importer_releve_for_actor(etab, gu, gr, &releve(inconnu, true))
        .await
        .expect("confirmé");
    ent.importer_releve_for_actor(etab, gu, gr, &releve(inconnu, false))
        .await
        .expect("déjà confirmé une fois");
    let mut futur = releve(inconnu, false);
    futur.contenu = futur.contenu.replace("2026-", "2099-");
    assert!(
        matches!(
            ent.importer_releve_for_actor(etab, gu, gr, &futur).await,
            Err(EntDbError::SaisieInvalide(_))
        ),
        "date à venir"
    );

    // Un rapprochement en cours : le second est refusé tout de suite, sans attendre avec une connexion.
    let mut garde = ent.pool_verif().begin().await.unwrap();
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('ent_fin_rapprochement:' || $1::TEXT, 0))",
    )
    .bind(etab)
    .execute(&mut *garde)
    .await
    .unwrap();
    assert!(est_conflit(
        ent.rapprocher_for_actor(etab, gu, gr, &RapprocherBody { releve_id: None })
            .await
    ));
    garde.rollback().await.unwrap();
    ent.rapprocher_for_actor(etab, gu, gr, &RapprocherBody { releve_id: None })
        .await
        .expect("libre");
}

/// Un rejet lu sur un relevé ou saisi par l'ancienne route est une R-transaction ; la famille ne lit jamais « débiteur décédé ».
#[tokio::test]
async fn rejet_par_l_ancienne_route_est_une_rtransaction_au_libelle_neutre() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let f = famille(&ent, &c, lea, &[(1, 5_000, d(annee_alea(), 3, 5))]).await;
    let poser = |code: &'static str| {
        let ent = &ent;
        let f = &f;
        async move {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_fac_sepa_prelevement (id, etablissement_id, mandat_id, facture_id, foyer_id, montant_centimes, date_execution, end_to_end_id, statut) VALUES ($1, $2, $3, $4, $5, 1000, '2026-03-10', $6, 'exporte')")
                .bind(id).bind(etab).bind(f.mandat).bind(f.facture).bind(f.foyer).bind(format!("SDD-{}", &id.simple().to_string()[..20]))
                .execute(ent.pool_verif()).await.unwrap();
            let p = ent
                .rejeter_prelevement_for_actor(etab, id, gr, code, gu)
                .await
                .unwrap();
            assert_eq!(p.statut, domain_eleve::PrelevementStatut::Rejete);
            sqlx::query_as::<_, (String, String, String)>("SELECT type, code_motif, explication FROM ent_pay_rtransaction WHERE prelevement_id = $1")
                .bind(id).fetch_one(ent.pool_verif()).await.unwrap()
        }
    };
    let (nature, code, texte) = poser("MD07").await;
    assert_eq!((nature.as_str(), code.as_str()), ("reject", "MD07"));
    let familles = ent
        .incidents_famille_for_actor(etab, lea, PARENT)
        .await
        .unwrap();
    assert!(!familles.is_empty());
    for t in familles
        .iter()
        .flat_map(|i| [&i.explication, &i.libelle_motif])
        .chain([&texte])
    {
        assert!(!t.to_lowercase().contains("décédé"), "{t}");
    }
    let compta = ent
        .rtransactions_for_actor(etab, gu, gr, Some(f.foyer), None)
        .await
        .unwrap();
    assert_eq!(
        compta[0].libelle_motif, "Débiteur décédé",
        "la comptabilité lit le motif exact"
    );
    let (_, code, _) = poser("motif inconnu de la banque").await;
    assert_eq!(code, "MS03");
}
