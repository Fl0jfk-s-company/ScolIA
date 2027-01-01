//! Socle 25, contre-revue de la PR 643 : envoi rejoué, crédit d'un règlement annulé, lot produit sans issue, échéance payée au
//! guichet, surendettement après effacement, plafond d'espèces commun, quitus et attestations avec avoir, lecture au guichet.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::finances::aujourd_hui;
use crate::tests_paiements_p3::{
    annee_alea, compta, compter, couple_n3, creancier_pret, d, direction, famille, labo, midi,
    Famille, PARENT,
};
use chrono::{Duration, NaiveDate};
use ent_auth::Role;
use ent_types::finances::{ExportComptableBody, PreparationBody};
use ent_types::paiements_attestation::AttestationDemande;
use ent_types::paiements_banque::{AffecterBody, ImporterReleveBody};
use ent_types::paiements_caisse::CreerRemiseBody;
use ent_types::paiements_plans::{
    EnvoyerDossierBody, MotifBody, PreparerDossierBody, ProposerPlanBody,
};
use ent_types::paiements_porte_monnaie::{OuvrirPorteMonnaieBody, RechargeBody};
use ent_types::paiements_prelevements::{PreparerLotBody, RemettreLotBody, RemiseCourrierBody};
use ent_types::paiements_recouvrement::*;
use ent_types::paiements_reglement::*;
use ent_types::paiements_surendettement::{DecisionSurendettementBody, DeclarerSurendettementBody, EcheancierCommissionBody};
use uuid::Uuid;

fn reglement(foyer: Uuid, moyen: &str, montant: i64, cle: Option<String>) -> EncaisserBody {
    EncaisserBody {
        foyer_id: foyer,
        moyen: moyen.into(),
        montant_centimes: montant,
        recu_le: None,
        reference: None,
        payeur_libelle: None,
        imputations: None,
        cle_idempotence: cle,
    }
}

fn cle() -> Option<String> {
    Some(Uuid::new_v4().to_string())
}

fn erreur_de_saisie() -> AnnulerReglementBody {
    AnnulerReglementBody {
        nature: "erreur_saisie".into(),
        motif: "saisi sur le mauvais compte".into(),
    }
}

pub(crate) fn est_conflit<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::ConflitDossier(_) | EntDbError::ConflitDossierDetail(_))
    )
}

/// Même clé et même contenu : le règlement existant est rendu, reçu compris ; contenu différent : refus. Une autre clé enregistre.
#[tokio::test]
async fn un_envoi_rejoue_rend_le_reglement_deja_enregistre() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, (u, r)) = (c.etablissement_id, compta(&c));
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 20_000, aujourd_hui() + Duration::days(30))],
    )
    .await;
    let corps = reglement(f.foyer, "cheque", 20_000, cle());
    let premier = ent.encaisser_for_actor(etab, u, r, &corps).await.unwrap();
    let second = ent
        .encaisser_for_actor(etab, u, r, &corps)
        .await
        .expect("nouvel essai du même envoi");
    assert_eq!(second, premier, "même règlement, même reçu, même quittance");
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_reglement WHERE foyer_id = $1",
            f.foyer
        )
        .await,
        1
    );
    let mut autre = corps.clone();
    autre.montant_centimes = 19_000;
    assert!(
        est_conflit(ent.encaisser_for_actor(etab, u, r, &autre).await),
        "même clé, autre contenu"
    );
    // Le mois suivant : une autre clé, un autre règlement.
    ent.encaisser_for_actor(etab, u, r, &reglement(f.foyer, "cheque", 20_000, cle()))
        .await
        .expect("deuxième règlement du foyer");
    // Annulé : le même envoi ne le ressuscite pas.
    ent.annuler_reglement_for_actor(etab, u, r, premier.reglement_id, &erreur_de_saisie())
        .await
        .unwrap();
    assert!(est_conflit(
        ent.encaisser_for_actor(etab, u, r, &corps).await
    ));
}

/// Une série renvoyée après une coupure ne double aucun chèque.
#[tokio::test]
async fn une_serie_rejouee_ne_double_aucun_cheque() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, (u, r)) = (c.etablissement_id, compta(&c));
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 90_000, aujourd_hui() + Duration::days(30))],
    )
    .await;
    let l = |m: i64| LigneSerie {
        foyer_id: f.foyer,
        montant_centimes: m,
        reference: Some(format!("CHQ-{m}")),
        payeur_libelle: None,
    };
    // La première passe n'a enregistré que le premier chèque (coupure) : même clé, même rang.
    let mut b = SerieBody {
        total_bordereau_centimes: 1_000,
        recu_le: None,
        lignes: vec![l(1_000)],
        cle_idempotence: cle(),
    };
    let s1 = ent.encaisser_serie_for_actor(etab, u, r, &b).await.unwrap();
    assert!(!s1.enregistres[0].deja);
    b.lignes.push(l(2_000));
    b.total_bordereau_centimes = 3_000;
    let s2 = ent.encaisser_serie_for_actor(etab, u, r, &b).await.unwrap();
    assert_eq!(
        s2.enregistres.iter().map(|x| x.deja).collect::<Vec<_>>(),
        vec![true, false]
    );
    assert_eq!(
        s2.enregistres[0].reglement_id,
        s1.enregistres[0].reglement_id
    );
    assert_eq!(
        (s2.total_enregistre_centimes, s2.exceptions.len()),
        (3_000, 0)
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_reglement WHERE foyer_id = $1",
            f.foyer
        )
        .await,
        2
    );
}

/// Le trop-perçu d'un règlement annulé n'est ni affiché, ni repris, ni remboursable ; déjà consommé, il bloque l'annulation.
#[tokio::test]
async fn le_credit_d_un_reglement_annule_n_existe_plus() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, (u, r)) = (c.etablissement_id, compta(&c));
    let echeance = aujourd_hui() + Duration::days(30);
    // Annulé avant la reprise des crédits.
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 20_000, echeance)]).await;
    let e = ent
        .encaisser_for_actor(etab, u, r, &reglement(f.foyer, "cheque", 30_000, None))
        .await
        .unwrap();
    assert_eq!(
        ent.compte_foyer_for_actor(etab, u, r, f.foyer)
            .await
            .unwrap()
            .credit_centimes,
        10_000
    );
    ent.annuler_reglement_for_actor(etab, u, r, e.reglement_id, &erreur_de_saisie())
        .await
        .unwrap();
    assert_eq!(
        ent.compte_foyer_for_actor(etab, u, r, f.foyer)
            .await
            .unwrap()
            .credit_centimes,
        0
    );
    let rap = ent.ouvrir_credits_for_actor(etab, u, r).await.unwrap();
    assert!(
        rap.crees.iter().all(|x| x.foyer_id != f.foyer),
        "aucun crédit pour un argent jamais reçu"
    );
    // I4 : la pièce rouverte n'est plus lettrée.
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_lettrage WHERE facture_id = $1 AND code IS NOT NULL",
            f.facture
        )
        .await,
        0
    );
    // Garde SQL.
    assert!(sqlx::query("INSERT INTO ent_pay_credit (id, etablissement_id, numero, foyer_id, origine, source_reglement_id, montant_centimes) VALUES ($1, $2, 999999, $3, 'trop_percu', $4, 10000)")
        .bind(Uuid::new_v4()).bind(etab).bind(f.foyer).bind(e.reglement_id).execute(ent.pool_verif()).await.is_err());

    // Annulé après la reprise, crédit intact : il tombe à zéro.
    let g = famille(&ent, &c, c.parent_lea.user_id, &[(1, 5_000, echeance)]).await;
    let e = ent
        .encaisser_for_actor(etab, u, r, &reglement(g.foyer, "cheque", 8_000, None))
        .await
        .unwrap();
    ent.ouvrir_credits_for_actor(etab, u, r).await.unwrap();
    let credit = ent
        .credits_for_actor(etab, u, r, Some(g.foyer), true)
        .await
        .unwrap()
        .remove(0);
    ent.annuler_reglement_for_actor(etab, u, r, e.reglement_id, &erreur_de_saisie())
        .await
        .unwrap();
    assert!(ent
        .credits_for_actor(etab, u, r, Some(g.foyer), true)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.compte_foyer_for_actor(etab, u, r, g.foyer)
            .await
            .unwrap()
            .credit_centimes,
        0
    );
    assert!(ent
        .demander_remboursement_for_actor(
            etab,
            u,
            r,
            credit.id,
            &DemanderRemboursementBody {
                mode: "cheque".into(),
                montant_centimes: Some(1_000)
            }
        )
        .await
        .is_err());

    // Crédit déjà réservé par un remboursement : l'annulation est refusée tant qu'il n'est pas rendu.
    let h = famille(&ent, &c, c.parent_lea.user_id, &[(1, 5_000, echeance)]).await;
    let e = ent
        .encaisser_for_actor(etab, u, r, &reglement(h.foyer, "cheque", 8_000, None))
        .await
        .unwrap();
    ent.ouvrir_credits_for_actor(etab, u, r).await.unwrap();
    let credit = ent
        .credits_for_actor(etab, u, r, Some(h.foyer), true)
        .await
        .unwrap()
        .remove(0);
    let dem = ent
        .demander_remboursement_for_actor(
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
    assert!(est_conflit(
        ent.annuler_reglement_for_actor(etab, u, r, e.reglement_id, &erreur_de_saisie())
            .await
    ));
    ent.annuler_remboursement_for_actor(
        etab,
        u,
        r,
        dem.id,
        &AnnulerRemboursementBody {
            motif: "chèque impayé".into(),
        },
    )
    .await
    .unwrap();
    ent.annuler_reglement_for_actor(etab, u, r, e.reglement_id, &erreur_de_saisie())
        .await
        .expect("crédit rendu : annulable");
}

/// L'export comptable reprend l'annulation d'un règlement en écriture inverse : trésorerie et client reviennent à zéro.
#[tokio::test]
async fn l_annulation_d_un_reglement_sort_en_ecriture_inverse() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, (u, r)) = (c.etablissement_id, compta(&c));
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 12_345, aujourd_hui() + Duration::days(30))],
    )
    .await;
    let e = ent
        .encaisser_for_actor(etab, u, r, &reglement(f.foyer, "cheque", 12_345, None))
        .await
        .unwrap();
    ent.annuler_reglement_for_actor(etab, u, r, e.reglement_id, &erreur_de_saisie())
        .await
        .unwrap();
    // Une période close, loin de celles des autres tests : les deux lignes sont reculées par la voie de test.
    let jour = aujourd_hui() - Duration::days(900 + (Uuid::new_v4().as_u128() % 2_000) as i64);
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_fac_encaissement SET encaisse_at = $2::date + interval '12 hours' WHERE reglement_id = $1").bind(e.reglement_id).bind(jour).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    let (du, dr) = direction(&c);
    let exp = ent
        .exporter_comptabilite_for_actor(
            etab,
            du,
            dr,
            &ExportComptableBody {
                debut: jour,
                fin: jour,
            },
        )
        .await
        .unwrap();
    let contenu = exp.contenu.unwrap();
    let nos: Vec<&str> = contenu
        .lines()
        .filter(|l| l.contains("Règlement F3-") || l.contains("Annulation du règlement F3-"))
        .collect();
    assert_eq!(
        nos.len(),
        4,
        "encaissement et annulation, deux lignes chacun : {contenu}"
    );
    assert_eq!(
        nos.iter()
            .filter(|l| l.contains("Annulation du règlement"))
            .count(),
        2
    );
    assert_eq!(
        (exp.total_debit_centimes, exp.total_credit_centimes),
        (24_690, 24_690)
    );
}

/// Pré-notifie (preuve par courrier), prépare, valide et produit le fichier du lot de mars d'une famille.
async fn lot_produit(ent: &PgEnt, c: &LaboCast, f: &Famille, an: i32) -> Uuid {
    let etab = c.etablissement_id;
    let (_, (vu, vr)) = couple_n3(ent, c).await;
    let (gu, gr) = compta(c);
    let jour = d(an, 2, 10);
    ent.preparer_prenotifications(etab, gu, gr, Some(f.foyer), jour, midi(jour))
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
                reference: "LRAR contre-revue".into(),
            },
            jour,
        )
        .await
        .unwrap();
    }
    let lot = lot_valide(ent, c, an).await;
    ent.fichier_lot(etab, vu, vr, lot, midi(jour))
        .await
        .unwrap();
    lot
}

async fn lot_valide(ent: &PgEnt, c: &LaboCast, an: i32) -> Uuid {
    let etab = c.etablissement_id;
    let (_, (vu, vr)) = couple_n3(ent, c).await;
    let (gu, gr) = compta(c);
    let jour = d(an, 2, 10);
    let lot = ent
        .preparer_lot(
            etab,
            gu,
            gr,
            &PreparerLotBody {
                mois: format!("{an}-03"),
                serie: None, exclure_foyers: vec![],
            },
            jour,
            midi(jour),
        )
        .await
        .unwrap();
    assert_eq!(lot.lot.nb_lignes, 1, "{:?}", lot.ecartes);
    ent.valider_lot(etab, vu, vr, lot.lot.id, midi(jour))
        .await
        .unwrap();
    lot.lot.id
}

fn remise(depose_le: Option<NaiveDate>) -> RemettreLotBody {
    RemettreLotBody {
        mode: None,
        reference: None,
        depose_le,
    }
}

/// B2 : une échéance payée au guichet après la production du fichier périme le lot (contrôle par échéance, pas par facture) ; il
/// s'annule sous attestation de non-dépôt et le mois se refait.
#[tokio::test]
async fn un_lot_produit_et_perime_s_annule_sous_attestation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    creancier_pret(&ent, &c, "FR14 2004 1010 0505 0001 3M02 606").await;
    let (_, (vu, vr)) = couple_n3(&ent, &c).await;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    let jour = d(an, 2, 10);
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 10_000, d(an, 3, 5)), (2, 90_000, d(an, 9, 5))],
    )
    .await;
    let lot = lot_produit(&ent, &c, &f, an).await;
    // La famille règle l'échéance de mars : la facture doit encore 900 €, l'échéance plus rien.
    let e = ent
        .encaisser_for_actor(etab, gu, gr, &reglement(f.foyer, "cheque", 10_000, None))
        .await
        .unwrap();
    assert!(
        est_conflit(
            ent.remettre_lot(etab, vu, vr, lot, &remise(None), jour, midi(jour))
                .await
        ),
        "échéance déjà payée : pas de remise"
    );
    // Sans attestation : refus. Avec : annulé, tracé, et le mois est libre.
    assert!(est_conflit(
        ent.annuler_lot_for_actor(etab, vu, vr, lot, "une famille a payé")
            .await
    ));
    let a = ent
        .annuler_lot_atteste_for_actor(etab, vu, vr, lot, "une famille a payé", true)
        .await
        .expect("annulation attestée");
    assert_eq!(a.statut, "annule");
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_fin_journal WHERE objet_id = $1 AND action = 'lot.annuler' AND detail LIKE '%non déposé%'", lot).await, 1);
    ent.annuler_reglement_for_actor(etab, gu, gr, e.reglement_id, &erreur_de_saisie())
        .await
        .unwrap();
    let refait = lot_valide(&ent, &c, an).await;
    assert_ne!(refait, lot);
    // I7 : le mandat change de version après la préparation : le lot est périmé.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET version = version + 1 WHERE id = $1")
        .bind(f.mandat)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(est_conflit(
        ent.fichier_lot(etab, vu, vr, refait, midi(jour)).await
    ));
    ent.annuler_lot_for_actor(etab, vu, vr, refait, "mandat modifié")
        .await
        .unwrap();
    // B3c : une procédure déclarée après la préparation périme le lot.
    let encore = lot_valide(&ent, &c, an).await;
    sqlx::query("INSERT INTO ent_pay_surendettement (id, etablissement_id, numero, foyer_id, commission, date_recevabilite, creance_centimes, nb_pieces, ouvert_par) VALUES ($1, $2, $3, $4, 'Rouen', $5, 0, 0, $6)")
        .bind(Uuid::new_v4()).bind(etab).bind((Uuid::new_v4().as_u128() % 1_000_000_000) as i64 + 1_000).bind(f.foyer).bind(d(an, 3, 5)).bind(gu)
        .execute(ent.pool_verif()).await.unwrap();
    assert!(est_conflit(
        ent.fichier_lot(etab, vu, vr, encore, midi(jour)).await
    ));
    ent.annuler_lot_for_actor(etab, vu, vr, encore, "surendettement")
        .await
        .unwrap();
}

/// B2 et I5 : le dépôt réel d'un lot périmé se constate ; la banque a prélevé le montant plein, l'excédent devient un crédit.
#[tokio::test]
async fn un_depot_deja_fait_se_constate_et_l_excedent_devient_un_credit() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    creancier_pret(&ent, &c, "FR14 2004 1010 0505 0001 3M02 606").await;
    let (_, (vu, vr)) = couple_n3(&ent, &c).await;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    let jour = d(an, 2, 10);
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 10_000, d(an, 3, 5))]).await;
    let lot = lot_produit(&ent, &c, &f, an).await;
    ent.encaisser_for_actor(etab, gu, gr, &reglement(f.foyer, "cheque", 7_000, None))
        .await
        .unwrap();
    assert!(est_conflit(
        ent.remettre_lot(etab, vu, vr, lot, &remise(None), jour, midi(jour))
            .await
    ));
    let demain = jour + Duration::days(1);
    assert!(
        matches!(
            ent.remettre_lot(etab, vu, vr, lot, &remise(Some(demain)), jour, midi(jour))
                .await,
            Err(EntDbError::SaisieInvalide(_))
        ),
        "dépôt futur"
    );
    let avant = jour - Duration::days(1);
    assert!(
        matches!(
            ent.remettre_lot(
                etab,
                vu,
                vr,
                lot,
                &remise(Some(avant)),
                demain,
                midi(demain)
            )
            .await,
            Err(EntDbError::SaisieInvalide(_))
        ),
        "avant le fichier"
    );
    let l = ent
        .remettre_lot(etab, vu, vr, lot, &remise(Some(jour)), demain, midi(demain))
        .await
        .expect("dépôt constaté");
    assert_eq!(l.statut, "remis");
    let rap = ent
        .constater_lot(etab, vu, vr, lot, d(an, 4, 5))
        .await
        .unwrap();
    assert_eq!((rap.executes, rap.montant_centimes), (1, 10_000));
    let credits = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap();
    assert_eq!(
        credits
            .iter()
            .map(|x| (x.libelle_origine.as_str(), x.reste_centimes))
            .collect::<Vec<_>>(),
        vec![("Prélèvement en trop", 7_000)]
    );
    assert_eq!(
        ent.compte_foyer_for_actor(etab, gu, gr, f.foyer)
            .await
            .unwrap()
            .credit_centimes,
        7_000
    );
}

/// B3 : pendant la procédure, tout est gelé ; après l'effacement, la dette éteinte ne se relance, ne se prélève, ni ne se poursuit.
#[tokio::test]
async fn une_dette_effacee_ne_se_reclame_plus() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (du, dr) = direction(&c);
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 30_000, aujourd_hui() - Duration::days(40))],
    )
    .await;
    let nos = |r: ent_types::finances::RapportRelancesDto| {
        r.proposees
            .into_iter()
            .filter(|x| x.facture_id == f.facture)
            .collect::<Vec<_>>()
    };
    // Une relance et un dossier préparés avant la procédure.
    let relance = nos(ent.proposer_relances_for_actor(etab, gu, gr).await.unwrap()).remove(0);
    let preparer = PreparerDossierBody {
        foyer_id: f.foyer,
        nature: "mise_en_demeure".into(),
        pieces: None,
        note: None,
    };
    let motif = |m: &str| MotifBody { motif: m.into() };
    let dossier = ent
        .preparer_dossier_for_actor(etab, gu, gr, &preparer)
        .await
        .unwrap();
    ent.decider_dossier_for_actor(
        etab,
        du,
        dr,
        dossier.id,
        &motif("Sans nouvelles depuis un mois"),
    )
    .await
    .unwrap();
    let s = ent
        .declarer_surendettement_for_actor(
            etab,
            gu,
            gr,
            &DeclarerSurendettementBody {
                foyer_id: f.foyer,
                commission: "Rouen".into(),
                date_recevabilite: aujourd_hui() - Duration::days(2),
                date_bodacc: None,
            },
        )
        .await
        .unwrap();
    let plan = ProposerPlanBody {
        foyer_id: f.foyer,
        nb_echeances: 3,
        premiere_echeance: aujourd_hui() + Duration::days(30),
    };
    let envoi = EnvoyerDossierBody {
        mode: "lrar".into(),
        reference: "LRAR 9".into(),
    };
    let mut injonction = preparer.clone();
    injonction.nature = "injonction".into();
    // Deux fois : procédure ouverte, puis dette effacée.
    for etape in ["ouvert", "efface"] {
        if etape == "efface" {
            // Jamais par la personne qui a ouvert la procédure.
            let par_l_ouvreur = DecisionSurendettementBody {
                decision: "efface".into(),
                motif: "Effacement partiel".into(),
                perte_centimes: Some(30_000),
                echeancier: None,
            };
            assert!(ent.decider_surendettement_for_actor(etab, gu, gr, s.id, &par_l_ouvreur).await.is_err());
            ent.decider_surendettement_for_actor(
                etab,
                du,
                dr,
                s.id,
                &DecisionSurendettementBody {
                    decision: "efface".into(),
                    motif: "Effacement partiel".into(),
                    perte_centimes: Some(30_000),
                    echeancier: None,
                },
            )
            .await
            .unwrap();
        }
        assert!(
            est_conflit(ent.proposer_plan_for_actor(etab, gu, gr, &plan).await),
            "{etape} : plan amiable"
        );
        assert!(
            est_conflit(
                ent.preparer_dossier_for_actor(etab, gu, gr, &injonction)
                    .await
            ),
            "{etape} : injonction"
        );
        assert!(
            est_conflit(
                ent.envoyer_dossier_for_actor(etab, du, dr, dossier.id, &envoi)
                    .await
            ),
            "{etape} : envoi"
        );
        assert!(
            est_conflit(
                ent.decider_relance_au(
                    etab,
                    gu,
                    gr,
                    relance.id,
                    true,
                    crate::tests_finances::jour_de_relance()
                )
                .await
            ),
            "{etape} : relance déjà proposée"
        );
        assert!(
            nos(ent.proposer_relances_for_actor(etab, gu, gr).await.unwrap()).is_empty(),
            "{etape} : nouvelle relance"
        );
        let prep = ent
            .preparer_prelevements_for_actor(
                etab,
                gu,
                gr,
                &PreparationBody {
                    date_execution: aujourd_hui() + Duration::days(40),
                },
            )
            .await
            .unwrap();
        assert!(
            prep.ecartes
                .iter()
                .any(|x| x.foyer_id == f.foyer && x.motif.contains("surendettement")),
            "{etape} : {:?}",
            prep.ecartes
        );
        assert_eq!(
            compter(
                &ent,
                "SELECT count(*) FROM ent_fac_sepa_prelevement WHERE foyer_id = $1",
                f.foyer
            )
            .await,
            0,
            "{etape} : ancienne préparation"
        );
    }
}

/// I3 (643b) : règlement et recharge partagent le plafond de 1 000 € d'espèces par foyer et par jour, dans les deux sens ; une
/// recharge renvoyée avec la même clé n'est inscrite qu'une fois.
#[tokio::test]
async fn plafond_d_especes_commun_et_recharge_rejouee() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, (u, r)) = (c.etablissement_id, compta(&c));
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 200_000, aujourd_hui() + Duration::days(30))],
    )
    .await;
    let (eleve,): (Uuid,) =
        sqlx::query_as("SELECT eleve_id FROM ent_eleve_lien WHERE foyer_id = $1")
            .bind(f.foyer)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let pm = ent
        .porte_monnaie_ouvrir_for_actor(
            etab,
            u,
            r,
            &OuvrirPorteMonnaieBody {
                eleve_id: eleve,
                foyer_id: f.foyer,
                seuil_bas_centimes: None,
                plancher_centimes: None,
            },
        )
        .await
        .unwrap();
    let rech = |m: i64, k: Option<String>| RechargeBody {
        montant_centimes: m,
        moyen: "especes".into(),
        reference: None,
        jour: None,
        cle_idempotence: k,
    };
    let premiere = rech(60_000, cle());
    let a = ent
        .porte_monnaie_recharger_for_actor(etab, u, r, pm.id, &premiere)
        .await
        .unwrap();
    let b = ent
        .porte_monnaie_recharger_for_actor(etab, u, r, pm.id, &premiere)
        .await
        .expect("rejeu, avant le plafond");
    assert_eq!((a.id, b.solde_apres_centimes), (b.id, 60_000));
    assert!(
        matches!(
            ent.encaisser_for_actor(etab, u, r, &reglement(f.foyer, "especes", 40_001, None))
                .await,
            Err(EntDbError::SaisieInvalide(_))
        ),
        "la recharge compte"
    );
    ent.encaisser_for_actor(etab, u, r, &reglement(f.foyer, "especes", 40_000, None))
        .await
        .expect("1 000 € juste");
    assert!(
        matches!(
            ent.porte_monnaie_recharger_for_actor(etab, u, r, pm.id, &rech(1, cle()))
                .await,
            Err(EntDbError::SaisieInvalide(_))
        ),
        "le règlement compte"
    );
}

async fn piece(
    ent: &PgEnt,
    etab: Uuid,
    foyer: Uuid,
    eleve: Uuid,
    nature: &str,
    total: i64,
) -> Uuid {
    let id = Uuid::new_v4();
    let pool = ent.pool_verif();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, type_piece, total_centimes) VALUES ($1,$2,$3,$4,'Contre-revue','brouillon',$5,$6)")
        .bind(id).bind(etab).bind(foyer).bind(format!("CR{}", &id.simple().to_string()[..9])).bind(nature).bind(total).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite, montant_unitaire_centimes, categorie) VALUES ($1,$2,$3,$4,'Scolarité',1,$5,'scolarite')")
        .bind(Uuid::new_v4()).bind(etab).bind(id).bind(eleve).bind(total).execute(pool).await.unwrap();
    sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', emise_at = now() WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    id
}

/// B5 et I1 (643b) : un avoir remboursé ne masque pas une facture impayée ; une attestation ne compte ni l'imputation d'un avoir ni
/// l'argent rendu.
#[tokio::test]
async fn quitus_et_attestation_avec_un_avoir_rembourse_puis_impute() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (du, dr) = direction(&c);
    let auj = aujourd_hui();
    let f = famille(&ent, &c, c.parent_lea.user_id, &[]).await;
    // La facture de la fabrique est vide : elle n'entre pas dans le compte.
    let (eleve,): (Uuid,) =
        sqlx::query_as("SELECT eleve_id FROM ent_eleve_lien WHERE foyer_id = $1")
            .bind(f.foyer)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    piece(&ent, etab, f.foyer, eleve, "facture", 100_000).await;
    ent.encaisser_for_actor(etab, gu, gr, &reglement(f.foyer, "cheque", 100_000, None))
        .await
        .unwrap();
    piece(&ent, etab, f.foyer, eleve, "avoir", -30_000).await;
    ent.ouvrir_credits_for_actor(etab, gu, gr).await.unwrap();
    let credit = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap()
        .remove(0);
    let demande = |t: &str| AttestationDemande {
        foyer_id: Some(f.foyer),
        type_attestation: t.into(),
        eleve_id: None,
        debut: Some(auj),
        fin: Some(auj),
    };
    let total = |a: ent_types::paiements_attestation::AttestationDto| a.total_centimes;
    // 100 € rendus par chèque : demandé par la comptabilité, validé par la direction.
    let dem = ent
        .demander_remboursement_for_actor(
            etab,
            gu,
            gr,
            credit.id,
            &DemanderRemboursementBody {
                mode: "cheque".into(),
                montant_centimes: Some(10_000),
            },
        )
        .await
        .unwrap();
    ent.valider_remboursement_for_actor(etab, du, dr, dem.id)
        .await
        .unwrap();
    ent.remettre_remboursement_for_actor(
        etab,
        du,
        dr,
        dem.id,
        &RemettreRemboursementBody {
            reference: "CHQ 1".into(),
        },
    )
    .await
    .unwrap();
    ent.executer_remboursement_for_actor(
        etab,
        du,
        dr,
        dem.id,
        &ExecuterRemboursementBody {
            execute_le: auj,
            mention: Some("chèque débité".into()),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        total(
            ent.attestation_delivrer_for_actor(etab, gu, gr, &demande("paiement"))
                .await
                .unwrap()
        ),
        90_000,
        "1 000 € versés, 100 € rendus"
    );
    ent.attestation_delivrer_for_actor(etab, gu, gr, &demande("quitus"))
        .await
        .expect("rien n'est dû");
    // Nouvelle facture de 200 € impayée : l'avoir ne la masque pas.
    let suivante = piece(&ent, etab, f.foyer, eleve, "facture", 20_000).await;
    assert!(
        est_conflit(
            ent.attestation_delivrer_for_actor(etab, gu, gr, &demande("quitus"))
                .await
        ),
        "facture impayée"
    );
    // Le payeur y impute le reste de l'avoir : plus rien n'est dû, et rien de plus n'a été versé.
    ent.imputer_credit_famille(
        etab,
        c.parent_lea.user_id,
        PARENT,
        credit.id,
        &ImputerCreditBody {
            facture_id: suivante,
            montant_centimes: None,
        },
    )
    .await
    .unwrap();
    ent.attestation_delivrer_for_actor(etab, gu, gr, &demande("quitus"))
        .await
        .expect("soldée par l'avoir");
    assert_eq!(
        total(
            ent.attestation_delivrer_for_actor(etab, gu, gr, &demande("paiement"))
                .await
                .unwrap()
        ),
        90_000
    );
    let releve = ent
        .attestation_delivrer_for_actor(etab, gu, gr, &demande("releve"))
        .await
        .unwrap();
    assert_eq!(releve.total_centimes, 0, "{:?}", releve.lignes);
    assert_eq!(
        releve
            .lignes
            .iter()
            .filter(|l| l.categorie.starts_with("Remboursement"))
            .count(),
        1
    );
}

/// B4 et I5 (643b) : l'accueil ne lit ni n'encaisse ; le secrétariat encaisse, et ne lit que le compte ouvert au guichet.
#[tokio::test]
async fn le_guichet_ne_lit_que_le_compte_ouvert() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (su, sr) = (c.administratif.user_id, Role::Administratif.as_str());
    let interdit = |r: Result<(), EntDbError>| matches!(r, Err(EntDbError::Forbidden));
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 10_000, aujourd_hui() + Duration::days(30))],
    )
    .await;
    // La facture a ouvert le compte du foyer (déclencheur de la facturation).
    let (compte,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_compte WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(f.foyer)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    // L'accueil : rien, même avec la vue guichet.
    let accueil = Role::Accueil.as_str();
    assert!(interdit(
        ent.reglements_for_actor(etab, su, accueil, None)
            .await
            .map(|_| ())
    ));
    assert!(interdit(
        ent.encaisser_for_actor(etab, su, accueil, &reglement(f.foyer, "cheque", 100, None))
            .await
            .map(|_| ())
    ));
    // Le secrétariat encaisse sans pouvoir lire la liste, ni un compte qu'il n'a pas ouvert.
    let e = ent
        .encaisser_for_actor(etab, su, sr, &reglement(f.foyer, "cheque", 4_000, None))
        .await
        .expect("encaissement au guichet");
    assert!(interdit(
        ent.reglements_for_actor(etab, su, sr, None)
            .await
            .map(|_| ())
    ));
    assert!(interdit(
        ent.reglements_for_actor(etab, su, sr, Some(f.foyer))
            .await
            .map(|_| ())
    ));
    assert!(interdit(
        ent.recu_for_actor(etab, su, sr, e.recu.id)
            .await
            .map(|_| ())
    ));
    assert!(
        interdit(
            ent.recu_for_actor(etab, su, sr, Uuid::new_v4())
                .await
                .map(|_| ())
        ),
        "un reçu inconnu ne se distingue pas"
    );
    assert!(interdit(
        ent.porte_monnaies_for_actor(etab, su, sr, Some(f.foyer))
            .await
            .map(|_| ())
    ));
    let demande = AttestationDemande {
        foyer_id: Some(f.foyer),
        type_attestation: "releve".into(),
        eleve_id: None,
        debut: Some(aujourd_hui()),
        fin: Some(aujourd_hui()),
    };
    assert!(interdit(
        ent.attestation_delivrer_for_actor(etab, su, sr, &demande)
            .await
            .map(|_| ())
    ));
    // Il ouvre le compte du payeur présent (quota, journal) : ce compte, et lui seul, se lit.
    let vue = ent
        .guichet_compte_for_actor(
            etab,
            su,
            sr,
            compte,
            ent_types::finances_comptes::AuthentificationGuichet::Presentiel,
        )
        .await
        .unwrap();
    assert_eq!(vue.foyer_id, f.foyer);
    assert_eq!(
        ent.reglements_for_actor(etab, su, sr, Some(f.foyer))
            .await
            .unwrap()
            .len(),
        1
    );
    ent.recu_for_actor(etab, su, sr, e.recu.id).await.unwrap();
    ent.porte_monnaies_for_actor(etab, su, sr, Some(f.foyer))
        .await
        .unwrap();
    ent.attestation_delivrer_for_actor(etab, su, sr, &demande)
        .await
        .unwrap();
    assert!(interdit(
        ent.reglements_for_actor(etab, su, sr, Some(c.foyer_tom_id))
            .await
            .map(|_| ())
    ));
    assert!(interdit(
        ent.reglements_for_actor(etab, su, sr, None)
            .await
            .map(|_| ())
    ));
    ent.reglements_for_actor(etab, gu, gr, None)
        .await
        .expect("la comptabilité lit tout");
}

/// Facture de 100 €, fichier de prélèvement déposé, chèque de 100 € saisi et remis en banque, prélèvement passé quand même : le
/// foyer a un crédit de 100 €. Rend la famille, le règlement en chèque et le crédit.
pub(crate) async fn cheque_et_prelevement(ent: &PgEnt, c: &LaboCast) -> (Famille, Uuid, CreditDto) {
    let etab = c.etablissement_id;
    creancier_pret(ent, c, "FR14 2004 1010 0505 0001 3M02 606").await;
    let (_, (vu, vr)) = couple_n3(ent, c).await;
    let (gu, gr) = compta(c);
    let an = annee_alea();
    let f = famille(ent, c, c.parent_lea.user_id, &[(1, 10_000, d(an, 3, 5))]).await;
    let lot = lot_produit(ent, c, &f, an).await;
    let e = ent
        .encaisser_for_actor(etab, gu, gr, &reglement(f.foyer, "cheque", 10_000, None))
        .await
        .unwrap();
    let demain = d(an, 2, 11);
    ent.remettre_lot(
        etab,
        vu,
        vr,
        lot,
        &remise(Some(d(an, 2, 10))),
        demain,
        midi(demain),
    )
    .await
    .unwrap();
    ent.constater_lot(etab, vu, vr, lot, d(an, 4, 5))
        .await
        .unwrap();
    let credit = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(credit.reste_centimes, 10_000);
    (f, e.reglement_id, credit)
}

fn par_cheque(montant: Option<i64>) -> DemanderRemboursementBody {
    DemanderRemboursementBody {
        mode: "cheque".into(),
        montant_centimes: montant,
    }
}

/// Demandé par la comptabilité, validé et remis par la direction, constaté.
pub(crate) async fn rembourser(ent: &PgEnt, c: &LaboCast, credit: Uuid) {
    let etab = c.etablissement_id;
    let (gu, gr) = compta(c);
    let (du, dr) = direction(c);
    let r = ent
        .demander_remboursement_for_actor(etab, gu, gr, credit, &par_cheque(None))
        .await
        .unwrap();
    ent.valider_remboursement_for_actor(etab, du, dr, r.id)
        .await
        .unwrap();
    ent.remettre_remboursement_for_actor(
        etab,
        du,
        dr,
        r.id,
        &RemettreRemboursementBody {
            reference: "CHQ 7".into(),
        },
    )
    .await
    .unwrap();
    ent.executer_remboursement_for_actor(
        etab,
        gu,
        gr,
        r.id,
        &ExecuterRemboursementBody {
            execute_le: aujourd_hui(),
            mention: None,
        },
    )
    .await
    .unwrap();
}

pub(crate) fn cheque_impaye() -> AnnulerReglementBody {
    AnnulerReglementBody {
        nature: "cheque_impaye".into(),
        motif: "sans provision".into(),
    }
}

async fn solde_et_credit(ent: &PgEnt, c: &LaboCast, foyer: Uuid) -> (i64, i64) {
    let (gu, gr) = compta(c);
    let v = ent
        .compte_foyer_for_actor(c.etablissement_id, gu, gr, foyer)
        .await
        .unwrap();
    (v.solde_centimes, v.credit_centimes)
}

/// R2 : le chèque annulé, le prélèvement ne fait plus que payer la pièce : le crédit retombe à zéro. Déjà réservé, l'annulation pour
/// erreur de saisie est refusée.
#[tokio::test]
async fn le_credit_d_un_prelevement_en_trop_suit_l_annulation_du_cheque() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (f, cheque, credit) = cheque_et_prelevement(&ent, &c).await;
    let dem = ent
        .demander_remboursement_for_actor(etab, gu, gr, credit.id, &par_cheque(Some(4_000)))
        .await
        .unwrap();
    assert!(
        est_conflit(
            ent.annuler_reglement_for_actor(etab, gu, gr, cheque, &erreur_de_saisie())
                .await
        ),
        "crédit réservé"
    );
    assert_eq!(
        solde_et_credit(&ent, &c, f.foyer).await,
        (0, 6_000),
        "un refus n'écrit rien"
    );
    ent.annuler_remboursement_for_actor(
        etab,
        gu,
        gr,
        dem.id,
        &AnnulerRemboursementBody {
            motif: "chèque saisi à tort".into(),
        },
    )
    .await
    .unwrap();
    ent.annuler_reglement_for_actor(etab, gu, gr, cheque, &erreur_de_saisie())
        .await
        .expect("crédit rendu : annulable");
    assert_eq!(
        solde_et_credit(&ent, &c, f.foyer).await,
        (0, 0),
        "100 € versés pour 100 € dus"
    );
    assert!(ent
        .demander_remboursement_for_actor(etab, gu, gr, credit.id, &par_cheque(Some(1)))
        .await
        .is_err());
}

/// R2 : un chèque réellement impayé s'enregistre toujours. Le remboursement pas encore parti s'annule ; l'argent déjà rendu redevient
/// dû par le foyer, pour un prélèvement en trop comme pour le trop-perçu du chèque lui-même.
#[tokio::test]
async fn un_cheque_impaye_s_enregistre_meme_si_le_credit_est_sorti() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let en_banque = |r: Uuid| CreerRemiseBody {
        reglement_ids: vec![r],
    };
    // Remboursement seulement demandé.
    let (f, cheque, credit) = cheque_et_prelevement(&ent, &c).await;
    ent.creer_remise_for_actor(etab, gu, gr, &en_banque(cheque))
        .await
        .unwrap();
    let dem = ent
        .demander_remboursement_for_actor(etab, gu, gr, credit.id, &par_cheque(None))
        .await
        .unwrap();
    ent.annuler_reglement_for_actor(etab, gu, gr, cheque, &cheque_impaye())
        .await
        .expect("impayé constaté");
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_pay_remboursement WHERE id = $1 AND statut = 'annule'",
            dem.id
        )
        .await,
        1
    );
    assert_eq!(solde_et_credit(&ent, &c, f.foyer).await, (0, 0));
    // Remboursement exécuté : 100 € reçus, 100 € rendus, la facture est de nouveau due.
    let (f, cheque, credit) = cheque_et_prelevement(&ent, &c).await;
    ent.creer_remise_for_actor(etab, gu, gr, &en_banque(cheque))
        .await
        .unwrap();
    rembourser(&ent, &c, credit.id).await;
    let a = ent
        .annuler_reglement_for_actor(etab, gu, gr, cheque, &cheque_impaye())
        .await
        .expect("impayé constaté");
    assert_eq!(a.factures_rouvertes, vec![f.facture]);
    assert_eq!(solde_et_credit(&ent, &c, f.foyer).await, (10_000, 0));
    ent.encaisser_for_actor(etab, gu, gr, &reglement(f.foyer, "cheque", 10_000, None))
        .await
        .unwrap();
    assert_eq!(
        solde_et_credit(&ent, &c, f.foyer).await,
        (0, 0),
        "régularisé, sans crédit ressuscité"
    );
    // Trop-perçu du chèque lui-même : 80 € pour 50 € dus, 30 € rendus, puis chèque impayé.
    let g = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 5_000, aujourd_hui() + Duration::days(30))],
    )
    .await;
    let e = ent
        .encaisser_for_actor(etab, gu, gr, &reglement(g.foyer, "cheque", 8_000, None))
        .await
        .unwrap();
    ent.creer_remise_for_actor(etab, gu, gr, &en_banque(e.reglement_id))
        .await
        .unwrap();
    ent.ouvrir_credits_for_actor(etab, gu, gr).await.unwrap();
    let credit = ent
        .credits_for_actor(etab, gu, gr, Some(g.foyer), true)
        .await
        .unwrap()
        .remove(0);
    rembourser(&ent, &c, credit.id).await;
    ent.annuler_reglement_for_actor(etab, gu, gr, e.reglement_id, &cheque_impaye())
        .await
        .expect("impayé constaté");
    assert_eq!(
        solde_et_credit(&ent, &c, g.foyer).await,
        (8_000, 0),
        "50 € de facture et 30 € rendus"
    );
}

/// Le trop-perçu d'un chèque a payé une autre facture, puis le chèque revient impayé : c'est cette facture qui se rouvre, pas celle du
/// chèque, sinon l'attestation de la catégorie payée garderait un argent jamais reçu.
#[tokio::test]
async fn un_credit_impute_se_reprend_sur_la_facture_qu_il_payait() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 5_000, aujourd_hui() + Duration::days(30))],
    )
    .await;
    let (eleve,): (Uuid,) =
        sqlx::query_as("SELECT eleve_id FROM ent_eleve_lien WHERE foyer_id = $1")
            .bind(f.foyer)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let e = ent
        .encaisser_for_actor(etab, gu, gr, &reglement(f.foyer, "cheque", 8_000, None))
        .await
        .unwrap();
    ent.creer_remise_for_actor(
        etab,
        gu,
        gr,
        &CreerRemiseBody {
            reglement_ids: vec![e.reglement_id],
        },
    )
    .await
    .unwrap();
    ent.ouvrir_credits_for_actor(etab, gu, gr).await.unwrap();
    let credit = ent
        .credits_for_actor(etab, gu, gr, Some(f.foyer), true)
        .await
        .unwrap()
        .remove(0);
    let autre = piece(&ent, etab, f.foyer, eleve, "facture", 3_000).await;
    ent.imputer_credit_famille(
        etab,
        c.parent_lea.user_id,
        PARENT,
        credit.id,
        &ImputerCreditBody {
            facture_id: autre,
            montant_centimes: None,
        },
    )
    .await
    .unwrap();
    let a = ent
        .annuler_reglement_for_actor(etab, gu, gr, e.reglement_id, &cheque_impaye())
        .await
        .expect("impayé constaté");
    let mut rouvertes = a.factures_rouvertes;
    rouvertes.sort();
    let mut attendues = vec![f.facture, autre];
    attendues.sort();
    assert_eq!(rouvertes, attendues);
    assert_eq!(solde_et_credit(&ent, &c, f.foyer).await, (8_000, 0));
    for facture in [f.facture, autre] {
        assert_eq!(
            compter(
                &ent,
                "SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fac_encaissement WHERE facture_id = $1",
                facture
            )
            .await,
            0,
            "aucun argent ne reste sur cette pièce"
        );
    }
}

/// R3 : mandat révoqué entre le dépôt réel du fichier et sa constatation : la banque prélève, la ligne repart avec le lot.
#[tokio::test]
async fn un_mandat_revoque_apres_le_depot_n_efface_pas_le_prelevement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    creancier_pret(&ent, &c, "FR14 2004 1010 0505 0001 3M02 606").await;
    let (_, (vu, vr)) = couple_n3(&ent, &c).await;
    let (gu, gr) = compta(&c);
    let an = annee_alea();
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 10_000, d(an, 3, 5))]).await;
    let lot = lot_produit(&ent, &c, &f, an).await;
    ent.revoquer_mandat_for_actor(etab, gu, gr, f.mandat, Some("révoqué par la famille"))
        .await
        .unwrap();
    let demain = d(an, 2, 11);
    assert!(
        est_conflit(
            ent.remettre_lot(etab, vu, vr, lot, &remise(None), demain, midi(demain))
                .await
        ),
        "pas de remise nouvelle"
    );
    ent.remettre_lot(
        etab,
        vu,
        vr,
        lot,
        &remise(Some(d(an, 2, 10))),
        demain,
        midi(demain),
    )
    .await
    .expect("dépôt constaté");
    assert_eq!(compter(&ent, "SELECT count(*) FROM ent_fac_sepa_prelevement WHERE lot_id = $1 AND statut = 'exporte'", lot).await, 1);
    let rap = ent
        .constater_lot(etab, vu, vr, lot, d(an, 4, 5))
        .await
        .unwrap();
    assert_eq!((rap.executes, rap.montant_centimes), (1, 10_000));
    assert_eq!(solde_et_credit(&ent, &c, f.foyer).await, (0, 0));
}

/// Dette de 300 € effacée (échéance d'il y a 40 jours) ; l'échéance de 100 € d'il y a 31 jours, postérieure, reste due.
async fn famille_apres_effacement(ent: &PgEnt, c: &LaboCast, avant: bool) -> (Famille, Vec<Uuid>) {
    let etab = c.etablissement_id;
    let (gu, gr) = compta(c);
    let (du, dr) = direction(c);
    let jour = |n: i64| aujourd_hui() - Duration::days(n);
    let f = famille(
        ent,
        c,
        c.parent_lea.user_id,
        &[(1, 30_000, jour(40)), (2, 10_000, jour(31))],
    )
    .await;
    let mut relances = vec![];
    if avant {
        relances = relances_de(ent, c, &f).await;
        assert_eq!(relances.len(), 1);
        assert_eq!(relances[0].1, 40_000);
    }
    let s = ent
        .declarer_surendettement_for_actor(
            etab,
            gu,
            gr,
            &DeclarerSurendettementBody {
                foyer_id: f.foyer,
                commission: "Rouen".into(),
                date_recevabilite: jour(35),
                date_bodacc: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(s.creance_centimes, 30_000);
    ent.decider_surendettement_for_actor(
        etab,
        du,
        dr,
        s.id,
        &DecisionSurendettementBody {
            decision: "efface".into(),
            motif: "Effacement".into(),
            perte_centimes: Some(30_000),
            echeancier: None,
        },
    )
    .await
    .unwrap();
    (f, relances.into_iter().map(|r| r.0).collect())
}

/// Propose les relances ; `(id, montant)` de celles de la famille.
async fn relances_de(ent: &PgEnt, c: &LaboCast, f: &Famille) -> Vec<(Uuid, i64)> {
    let (gu, gr) = compta(c);
    ent.proposer_relances_for_actor(c.etablissement_id, gu, gr)
        .await
        .unwrap()
        .proposees
        .into_iter()
        .filter(|x| x.facture_id == f.facture)
        .map(|x| (x.id, x.montant_du_centimes))
        .collect()
}

/// R4 : ce que la famille paie après la recevabilité couvre l'échéance encore exigible, pas la dette gelée : elle n'est ni relancée ni
/// prélevée une seconde fois.
#[tokio::test]
async fn un_paiement_apres_la_recevabilite_couvre_l_echeance_exigible() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (f, _) = famille_apres_effacement(&ent, &c, false).await;
    ent.encaisser_for_actor(etab, gu, gr, &reglement(f.foyer, "cheque", 10_000, None))
        .await
        .unwrap();
    let vue = ent
        .compte_foyer_for_actor(etab, gu, gr, f.foyer)
        .await
        .unwrap();
    assert_eq!(
        vue.echeances
            .iter()
            .map(|e| (e.echeance.id, e.echeance.couvert_centimes))
            .collect::<Vec<_>>(),
        vec![(f.echeances[0], 0), (f.echeances[1], 10_000)]
    );
    assert!(
        relances_de(&ent, &c, &f).await.is_empty(),
        "rien à relancer"
    );
    ent.preparer_prelevements_for_actor(
        etab,
        gu,
        gr,
        &PreparationBody {
            date_execution: aujourd_hui() + Duration::days(40),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fac_sepa_prelevement WHERE foyer_id = $1",
            f.foyer
        )
        .await,
        0,
        "rien à prélever"
    );
}

/// R5 : sur une facture mixte, la relance se confirme pour la seule part exigible, qu'elle ait été proposée avant ou après.
#[tokio::test]
async fn une_facture_en_partie_gelee_se_relance_pour_la_part_exigible() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let jour = crate::tests_finances::jour_de_relance();
    let (f, _) = famille_apres_effacement(&ent, &c, false).await;
    let nouvelles = relances_de(&ent, &c, &f).await;
    assert_eq!(nouvelles.len(), 1);
    assert_eq!(nouvelles[0].1, 10_000);
    let r = ent
        .decider_relance_au(etab, gu, gr, nouvelles[0].0, true, jour)
        .await
        .expect("part exigible");
    assert_eq!(
        (r.statut.as_str(), r.montant_du_centimes),
        ("envoyee", 10_000)
    );
    // Proposée pour 400 € avant la procédure : ramenée à 100 €.
    let (_, anciennes) = famille_apres_effacement(&ent, &c, true).await;
    let r = ent
        .decider_relance_au(etab, gu, gr, anciennes[0], true, jour)
        .await
        .expect("part exigible");
    assert_eq!(
        (r.statut.as_str(), r.montant_du_centimes),
        ("envoyee", 10_000)
    );
}

/// R6 : la ligne de relevé d'un prélèvement ne devient jamais un second règlement, même demandé à la main.
#[tokio::test]
async fn la_ligne_d_un_prelevement_ne_devient_pas_un_reglement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 15_000, aujourd_hui() + Duration::days(30))],
    )
    .await;
    let e2e = format!("SDD-{}", &Uuid::new_v4().simple().to_string()[..20]);
    sqlx::query("INSERT INTO ent_fac_sepa_prelevement (id, etablissement_id, mandat_id, facture_id, foyer_id, montant_centimes, date_execution, end_to_end_id, statut) VALUES ($1, $2, $3, $4, $5, 10000, '2026-03-10', $6, 'exporte')")
        .bind(Uuid::new_v4()).bind(etab).bind(f.mandat).bind(f.facture).bind(f.foyer).bind(&e2e)
        .execute(ent.pool_verif()).await.unwrap();
    // La pièce ne doit plus que 50 € : exception « trop perçu », la pièce est ouverte et le chèque a le montant de la ligne.
    let cheque = ent
        .encaisser_for_actor(etab, gu, gr, &reglement(f.foyer, "cheque", 10_000, None))
        .await
        .unwrap();
    let seq = format!("{}", Uuid::new_v4().as_u128() % 90_000_000 + 1_000);
    let imp = ent
        .importer_releve_for_actor(
            etab,
            gu,
            gr,
            &ImporterReleveBody {
                format: "camt".into(),
                contenu: crate::tests_paiements_p5::camt(
                    &seq,
                    &e2e,
                    10_000,
                    5_000,
                    "F9999-000000",
                    1_750,
                ),
                profil_id: None,
                compte_confirme: false,
            },
        )
        .await
        .unwrap();
    let ligne = ent
        .exceptions_for_actor(etab, gu, gr, Some(imp.releves[0].id))
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.raison == "trop_percu")
        .expect("trop perçu")
        .ligne
        .id;
    for (cible, objet) in [("facture", f.facture), ("reglement", cheque.reglement_id)] {
        let b = AffecterBody {
            cible: cible.into(),
            objet_id: Some(objet),
            motif: None,
        };
        assert!(
            est_conflit(ent.affecter_ligne_for_actor(etab, gu, gr, ligne, &b).await),
            "{cible}"
        );
    }
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fin_reglement WHERE foyer_id = $1",
            f.foyer
        )
        .await,
        1
    );
}

/// 25 P13 — l'échéancier fixé par la commission donne à la famille de quoi payer, puis l'effacement passe en perte ce qui est gelé,
/// sans toucher à l'échéance postérieure à la recevabilité.
#[tokio::test]
async fn la_commission_fixe_un_echeancier_puis_efface() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let (du, dr) = direction(&c);
    let jour = |n: i64| aujourd_hui() - Duration::days(n);
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 30_000, jour(40)), (2, 10_000, jour(31))]).await;
    let s = ent
        .declarer_surendettement_for_actor(
            etab,
            gu,
            gr,
            &DeclarerSurendettementBody { foyer_id: f.foyer, commission: "Rouen".into(), date_recevabilite: jour(35), date_bodacc: None },
        )
        .await
        .unwrap();
    let decision = |decision: &str, perte: Option<i64>, echeancier: Option<EcheancierCommissionBody>| DecisionSurendettementBody {
        decision: decision.into(),
        motif: "Décision de la commission".into(),
        perte_centimes: perte,
        echeancier,
    };
    let sans = decision("plan", None, None);
    assert!(ent.decider_surendettement_for_actor(etab, du, dr, s.id, &sans).await.is_err(), "un plan sans échéancier");
    let trop = EcheancierCommissionBody { nb_echeances: 3, premiere_echeance: aujourd_hui() + Duration::days(30), montant_centimes: Some(40_000) };
    let trop = decision("plan", None, Some(trop));
    assert!(ent.decider_surendettement_for_actor(etab, du, dr, s.id, &trop).await.is_err(), "plus que la créance gelée");
    let ech = EcheancierCommissionBody { nb_echeances: 60, premiere_echeance: aujourd_hui() + Duration::days(30), montant_centimes: None };
    let r = ent.decider_surendettement_for_actor(etab, du, dr, s.id, &decision("plan", None, Some(ech))).await.unwrap();
    assert_eq!(r.statut, "plan");
    let numero = r.plan_numero.expect("un plan");
    let plan = ent.plans_for_actor(etab, gu, gr, None).await.unwrap().into_iter().find(|p| p.numero == numero).unwrap();
    assert_eq!((plan.statut.as_str(), plan.total_centimes), ("actif", 30_000));
    // L'évaluation lit un plan jamais signé sans échouer.
    ent.evaluer_plans(etab, gu, gr, aujourd_hui() + Duration::days(100)).await.unwrap();

    let trop_perdu = decision("efface", Some(35_000), None);
    assert!(est_conflit(ent.decider_surendettement_for_actor(etab, du, dr, s.id, &trop_perdu).await), "plus que la créance gelée");
    let r = ent.decider_surendettement_for_actor(etab, du, dr, s.id, &decision("efface", Some(12_000), None)).await.unwrap();
    assert_eq!((r.statut.as_str(), r.plan_numero), ("efface", None));
    let (perte, recevabilite): (i64, Option<NaiveDate>) = sqlx::query_as(
        "SELECT SUM(montant_centimes)::BIGINT, MAX(recevabilite) FROM ent_pay_creance_perte WHERE etablissement_id = $1 AND facture_id = $2",
    )
    .bind(etab)
    .bind(f.facture)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((perte, recevabilite), (12_000, Some(jour(35))));
    // L'échéance postérieure reste relancée.
    let relances = relances_de(&ent, &c, &f).await;
    assert_eq!(relances.iter().map(|x| x.1).collect::<Vec<_>>(), vec![10_000]);
}

/// 24 F16 — le relevé de sortie reprend les factures de l'élève avec ce qui reste dû.
#[tokio::test]
async fn le_releve_de_sortie_dit_ce_qui_reste_du() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 30_000, aujourd_hui() - Duration::days(40))]).await;
    let (eleve,): (Uuid,) = sqlx::query_as("SELECT eleve_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND foyer_id = $2")
        .bind(etab)
        .bind(f.foyer)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    // La facture du jeu d'essai est déjà émise : ses lignes sont figées, la garde est levée le temps de poser celle-ci.
    let mut conn = ent.pool_verif().acquire().await.unwrap();
    sqlx::query("SET session_replication_role = replica").execute(&mut *conn).await.unwrap();
    sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite, montant_unitaire_centimes, categorie) VALUES ($1,$2,$3,$4,'Scolarité',1,30000,'scolarite')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(f.facture)
        .bind(eleve)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("SET session_replication_role = DEFAULT").execute(&mut *conn).await.unwrap();
    drop(conn);
    let a = ent.apercu_sortie_for_actor(etab, gu, gr, eleve, aujourd_hui()).await.unwrap();
    assert_eq!(a.releve.len(), 1);
    assert_eq!((a.releve[0].total_centimes, a.releve[0].regle_centimes, a.releve[0].reste_centimes), (30_000, 0, 30_000));
    assert!(!a.releve[0].partagee);
}
