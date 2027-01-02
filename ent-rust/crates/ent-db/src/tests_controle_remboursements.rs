//! Contrôles d'audit sur les sorties d'argent : mandat du bénéficiaire, quatre yeux sur un crédit manuel, bourse réattribuée.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::champs_chiffres::ChampsSensibles;
use crate::tests_paiements_p3::{compta, direction, famille, labo, Famille, PARENT};
use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::paiements_recouvrement::*;
use uuid::Uuid;

fn echeance() -> NaiveDate {
    NaiveDate::from_ymd_opt(2130, 3, 5).unwrap()
}

/// Personne (comptabilité ou direction) qui peut à la fois créer un crédit et valider un remboursement.
async fn gestionnaire_validant(ent: &PgEnt, c: &LaboCast) -> (Uuid, &'static str) {
    let etab = c.etablissement_id;
    for p in [direction(c), compta(c)] {
        let gere = ent
            .a_action_etablissement(etab, p.0, p.1, Action::FacturationGerer)
            .await
            .unwrap();
        let exporte = ent
            .a_action_etablissement(etab, p.0, p.1, Action::FacturationExporter)
            .await
            .unwrap();
        if gere && exporte {
            return p;
        }
    }
    panic!("le jeu de labo doit avoir une personne qui gère et exporte la facturation");
}

async fn credit_manuel(ent: &PgEnt, c: &LaboCast, f: &Famille, p: (Uuid, &'static str)) -> Uuid {
    crate::tests_paiements_securite_643::caution_recue(ent, c, f.foyer, 5_000).await;
    let id = ent.creer_credit_for_actor(
        c.etablissement_id,
        p.0,
        p.1,
        &CreerCreditBody {
            foyer_id: f.foyer,
            origine: "caution".into(),
            montant_centimes: 5_000,
            motif: "Caution rendue".into(),
        },
    )
    .await
    .unwrap()
    .id;
    crate::tests_paiements_securite_643::valider_credit_manuel(ent, c, id, p.0).await;
    id
}

/// Second payeur du même foyer (parents séparés).
async fn second_payeur(ent: &PgEnt, c: &LaboCast, foyer: Uuid, parent: Uuid) {
    let etab = c.etablissement_id;
    let eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, regime, date_naissance) VALUES ($1, $2, 'Testremb', 'Cadet', 'actif', 'externe', '2016-01-01')")
        .bind(eleve)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, est_payeur, part_paiement) VALUES ($1, $2, $3, $4, $5, 'pere', true, 100)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(parent)
        .bind(foyer)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

async fn mandat_de(ent: &PgEnt, etab: Uuid, foyer: Uuid, payeur: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    let champs = ChampsSensibles::depuis_env();
    sqlx::query(
        "INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, titulaire, statut, signe_at, payeur_user_id)
         VALUES ($1, $2, $3, $4, $5, $6, 'actif', now(), $7)",
    )
    .bind(id)
    .bind(etab)
    .bind(foyer)
    .bind(format!("REMB-{}", id.simple()))
    .bind(champs.sceller("ent_fac_sepa_mandat", "iban", id, "FR7630006000011234567890189").unwrap())
    .bind(champs.sceller("ent_fac_sepa_mandat", "titulaire", id, "Titulaire").unwrap())
    .bind(payeur)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

async fn mandat_du_remboursement(ent: &PgEnt, id: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT mandat_id FROM ent_pay_remboursement WHERE id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

fn virement() -> DemanderRemboursementBody {
    DemanderRemboursementBody {
        mode: "virement".into(),
        montant_centimes: Some(100),
    }
}

#[tokio::test]
async fn virement_vers_le_mandat_du_beneficiaire_jamais_le_dernier_du_foyer() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let tom = c.parent_tom.user_id;
    let f = famille(&ent, &c, lea, &[(1, 5_000, echeance())]).await;
    second_payeur(&ent, &c, f.foyer, tom).await;
    // Le mandat de départ (sans payeur) est remplacé par un mandat par parent ; celui de l'autre parent est le plus récent.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'suspendu' WHERE id = $1")
        .bind(f.mandat)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let m_lea = mandat_de(&ent, etab, f.foyer, lea).await;
    let m_tom = mandat_de(&ent, etab, f.foyer, tom).await;
    let p = gestionnaire_validant(&ent, &c).await;
    let credit = credit_manuel(&ent, &c, &f, p).await;

    let dem = ent
        .demander_remboursement_famille(etab, lea, PARENT, credit, &virement())
        .await
        .unwrap();
    assert_eq!(mandat_du_remboursement(&ent, dem.id).await, Some(m_lea));

    // La comptabilité ne sait pas à qui rendre : refus, puis le mandat désigné sur le compte fait foi.
    assert!(matches!(
        ent.demander_remboursement_for_actor(etab, gu, gr, credit, &virement())
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    ent.designer_mandat_for_actor(etab, gu, gr, f.foyer, m_tom)
        .await
        .unwrap();
    let dem = ent
        .demander_remboursement_for_actor(etab, gu, gr, credit, &virement())
        .await
        .unwrap();
    assert_eq!(mandat_du_remboursement(&ent, dem.id).await, Some(m_tom));

    // Un payeur sans mandat à son nom n'est jamais remboursé sur celui de l'autre, même désigné.
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'suspendu' WHERE id = $1")
        .bind(m_lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(matches!(
        ent.demander_remboursement_famille(etab, lea, PARENT, credit, &virement())
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

#[tokio::test]
async fn createur_du_credit_manuel_ne_valide_pas_son_remboursement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let lea = c.parent_lea.user_id;
    let f = famille(&ent, &c, lea, &[(1, 5_000, echeance())]).await;
    let p = gestionnaire_validant(&ent, &c).await;
    let credit = credit_manuel(&ent, &c, &f, p).await;
    // La demande vient de la famille : seul le créateur du crédit est en cause.
    let dem = ent
        .demander_remboursement_famille(
            etab,
            lea,
            PARENT,
            credit,
            &DemanderRemboursementBody {
                mode: "cheque".into(),
                montant_centimes: None,
            },
        )
        .await
        .unwrap();
    match ent
        .valider_remboursement_for_actor(etab, p.0, p.1, dem.id)
        .await
    {
        Err(EntDbError::ConflitDossier(m)) => assert!(m.contains("créateur"), "{m}"),
        autre => panic!("validation par le créateur acceptée : {autre:?}"),
    }
}

/// Pièce avec ses lignes, émise ou laissée en brouillon.
async fn piece(
    ent: &PgEnt,
    etab: Uuid,
    foyer: Uuid,
    eleve: Uuid,
    lignes: &[(String, i64)],
    emise: bool,
) {
    let facture = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes) VALUES ($1, $2, $3, $4, 'Scolarité', 'brouillon', 0)")
        .bind(facture)
        .bind(etab)
        .bind(foyer)
        .bind(format!("BR-{}", &facture.simple().to_string()[..12]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    for (cle, montant) in lignes {
        sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite, montant_unitaire_centimes, source_cle, categorie) VALUES ($1, $2, $3, $4, 'Ligne', 1, $5, $6, 'bourse')")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(facture)
            .bind(eleve)
            .bind(montant)
            .bind(cle)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    if emise {
        sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', emise_at = now() WHERE id = $1")
            .bind(facture)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn bourse_reattribuee_deduit_seulement_ce_qui_n_est_pas_deja_emis() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 5_000, echeance())]).await;
    let eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, regime, date_naissance) VALUES ($1, $2, 'Testremb', 'Boursier', 'actif', 'demi_pension', '2016-01-01')")
        .bind(eleve)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let prefixe = "annuel:2130-2131";
    let (ancien, nouveau) = (Uuid::new_v4(), Uuid::new_v4());
    let cle = |b: Uuid| format!("{prefixe}:{eleve}:bourse:{b}:{}", f.foyer);
    piece(&ent, etab, f.foyer, eleve, &[(cle(ancien), -120_000)], true).await;
    // Un brouillon sera recalculé : il ne compte pas.
    piece(&ent, etab, f.foyer, eleve, &[(cle(Uuid::new_v4()), -7_000)], false).await;

    let mut tx = ent.pool_verif().begin().await.unwrap();
    let deja = crate::finances::bourses_remplacees_deduites(&mut tx, etab, prefixe, eleve, &[nouveau])
        .await
        .unwrap();
    assert_eq!(deja.get(&f.foyer), Some(&120_000), "le dossier remplacé compte");
    // La bourse toujours en vigueur n'est pas retranchée d'elle-même (ni d'une seconde bourse légitime).
    let deja = crate::finances::bourses_remplacees_deduites(&mut tx, etab, prefixe, eleve, &[ancien, nouveau])
        .await
        .unwrap();
    assert!(deja.is_empty());
}

/// On ne rend pas plus de caution qu'on n'en a reçu : ni sans encaissement, ni au-delà de la part caution réglée.
#[tokio::test]
async fn caution_rendue_seulement_a_hauteur_de_ce_qui_est_encaisse() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 5_000, chrono::NaiveDate::from_ymd_opt(2031, 3, 5).unwrap())]).await;
    let demande = |montant| CreerCreditBody { foyer_id: f.foyer, origine: "caution".into(), montant_centimes: montant, motif: "Caution rendue".into() };
    let refus = ent.creer_credit_for_actor(etab, u, r, &demande(1_000)).await;
    assert!(format!("{refus:?}").contains("dépasse la caution reçue"), "{refus:?}");
    // La pièce de la famille porte une ligne de caution de 30 € sur 50 € : tant que rien n'est payé, rien à rendre.
    let article = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fin_article (id, etablissement_id, code, libelle, categorie, compte_produit) VALUES ($1, $2, 'CAUT-' || $1::text, 'Caution', 'frais', '275000')")
        .bind(article)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (facture,): (Uuid,) = sqlx::query_as("SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 LIMIT 1")
        .bind(etab)
        .bind(f.foyer)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let mut conn = ent.pool_verif().acquire().await.unwrap();
    sqlx::query("SET session_replication_role = replica").execute(&mut *conn).await.unwrap();
    sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, libelle, quantite, montant_unitaire_centimes, article_id) VALUES ($1, $2, $3, 'Caution', 1, 3000, $4)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(facture)
        .bind(article)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("SET session_replication_role = DEFAULT").execute(&mut *conn).await.unwrap();
    drop(conn);
    assert_eq!(ent.caution_foyer_for_actor(etab, u, r, f.foyer).await.unwrap().disponible_centimes, 0);
    // 35 € réglés : les 20 € d'autres lignes d'abord, 15 € de caution.
    ent.enregistrer_reglement_for_actor(etab, u, r, &ent_types::finances::ReglementBody { foyer_id: f.foyer, montant_centimes: 3_500, moyen: "cheque".into(), reference: Some("CHQ C".into()), recu_le: None })
        .await
        .unwrap();
    assert_eq!(ent.caution_foyer_for_actor(etab, u, r, f.foyer).await.unwrap().encaissee_centimes, 1_500);
    assert!(ent.creer_credit_for_actor(etab, u, r, &demande(1_501)).await.is_err());
    ent.creer_credit_for_actor(etab, u, r, &demande(1_500)).await.expect("la part encaissée se rend");
    assert!(ent.creer_credit_for_actor(etab, u, r, &demande(1)).await.is_err(), "jamais deux fois la même somme");
    // Caution reçue hors ENT : déclarée avec son motif, puis rendue.
    assert!(ent.declarer_caution_for_actor(etab, u, r, &DeclarerCautionBody { foyer_id: f.foyer, montant_centimes: 500, motif: " ".into() }).await.is_err());
    crate::tests_paiements_securite_643::caution_recue(&ent, &c, f.foyer, 500).await;
    ent.creer_credit_for_actor(etab, u, r, &demande(500)).await.expect("caution déclarée");
    assert!(sqlx::query("DELETE FROM ent_pay_caution_declaree WHERE foyer_id = $1").bind(f.foyer).execute(ent.pool_verif()).await.is_err());
}

/// Une déclaration mal saisie s'annule avec motif, une fois ; plus du tout quand la somme a été rendue.
#[tokio::test]
async fn une_declaration_de_caution_saisie_a_tort_s_annule() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let f = famille(&ent, &c, c.parent_lea.user_id, &[(1, 5_000, chrono::NaiveDate::from_ymd_opt(2031, 3, 5).unwrap())]).await;
    let declarer = |montant| DeclarerCautionBody { foyer_id: f.foyer, montant_centimes: montant, motif: "Reprise de l'ancien logiciel".into() };
    let motif = |m: &str| AnnulerCautionBody { motif: m.into() };
    let faux = ent.declarer_caution_for_actor(etab, u, r, &declarer(500_000)).await.unwrap().declarations[0].id;
    assert!(ent.annuler_declaration_caution_for_actor(etab, u, r, faux, &motif(" ")).await.is_err(), "sans motif");
    let (erreur, correct) = (motif("montant mal saisi"), motif("montant mal saisi"));
    let (a, b) = tokio::join!(
        ent.annuler_declaration_caution_for_actor(etab, u, r, faux, &erreur),
        ent.annuler_declaration_caution_for_actor(etab, u, r, faux, &correct),
    );
    assert_eq!([a.is_ok(), b.is_ok()].iter().filter(|x| **x).count(), 1, "double clic : une seule annulation");
    let s = ent.caution_foyer_for_actor(etab, u, r, f.foyer).await.unwrap();
    assert_eq!((s.declaree_centimes, s.disponible_centimes), (0, 0));
    assert_eq!(s.declarations[0].annulation_motif.as_deref(), Some("montant mal saisi"));
    let juste = ent.declarer_caution_for_actor(etab, u, r, &declarer(50_000)).await.unwrap().declarations[0].id;
    ent.creer_credit_for_actor(etab, u, r, &CreerCreditBody { foyer_id: f.foyer, origine: "caution".into(), montant_centimes: 1_000, motif: "Caution rendue".into() })
        .await
        .unwrap();
    let refus = ent.annuler_declaration_caution_for_actor(etab, u, r, juste, &motif("trop tard")).await;
    assert!(format!("{refus:?}").contains("déjà été rendue"), "{refus:?}");
    assert!(sqlx::query("DELETE FROM ent_pay_caution_annulation WHERE declaration_id = $1").bind(faux).execute(ent.pool_verif()).await.is_err());
}
