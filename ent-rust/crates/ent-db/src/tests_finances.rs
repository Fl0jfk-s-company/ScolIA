//! Socle 2, lot S2-9 : finances reliées, contre la base locale de test (feature
//! `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.
//!
//! Chaque scénario crée un établissement neuf (`seed_labo_cast`) et ses propres
//! élèves / foyers de test (aucune dépendance aux factures du jeu de labo).
//! Année facturée : 2030-2031 (lointaine : tout le calendrier est à venir).

use super::*;
use crate::finances_reactions::CONSOMMATEUR_FACTURATION;
use crate::outbox::{ConfigDistribution, Distributeur, Publier};
use chrono::{Duration, NaiveDate, Utc};
use domain_eleve::CreerMandatSepa;
use ent_auth::Role;
use ent_events::{types, AggregateKind, MetierEventDraft};
use ent_types::finances::*;
use serde_json::json;
use uuid::Uuid;

const ANNEE: &str = "2030-2031";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_mail_dry_run();
    })
    .await;
    Some((ent, cast))
}

fn distributeur(ent: &PgEnt, etab: Uuid) -> Distributeur {
    ent.distributeur(ConfigDistribution {
        taille_lot: 100,
        max_tentatives: 3,
        delai_base: std::time::Duration::ZERO,
        delai_max: std::time::Duration::ZERO,
        intervalle: std::time::Duration::from_millis(20),
        etablissement: Some(etab),
    })
}

/// Jour de confirmation d'une relance de palier 2 ou plus : le jour courant, ou le premier jour suivant où la règle S-176
/// (ni vendredi, ni veille d'un jour non ouvré) l'autorise. Sans cela, le test échouait les vendredis et samedis.
pub(crate) fn jour_de_relance() -> NaiveDate {
    let mut jour = crate::finances::aujourd_hui();
    while !crate::paiements_recouvrement::jour_relance_autorise(2, jour) {
        jour += Duration::days(1);
    }
    jour
}

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

fn compta(c: &LaboCast) -> (Uuid, &'static str) {
    (c.compta.user_id, Role::Compta.as_str())
}

fn direction(c: &LaboCast) -> (Uuid, &'static str) {
    (c.direction.user_id, Role::Direction.as_str())
}

async fn exec(ent: &PgEnt, sql: &str, ids: &[Uuid]) {
    let mut q = sqlx::query(sql);
    for i in ids {
        q = q.bind(*i);
    }
    q.execute(ent.pool_verif()).await.unwrap();
}

/// Correction de date de **test** sur une pièce figée (F0 : les déclencheurs d'immutabilité
/// la refuseraient) : on suspend les déclencheurs le temps de l'instruction, comme le
/// ferait un administrateur de base lors d'une reprise. Jamais utilisé par le code produit.
pub(crate) async fn exec_corrige(ent: &PgEnt, sql: &str, ids: &[Uuid]) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    let mut q = sqlx::query(sql);
    for i in ids {
        q = q.bind(*i);
    }
    q.execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
}

async fn compter(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    let (n,): (i64,) = sqlx::query_as(sql)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    n
}

async fn eleve(ent: &PgEnt, etab: Uuid, prenom: &str, naissance: NaiveDate, regime: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, regime, date_naissance)
         VALUES ($1, $2, 'Testfin', $3, 'actif', $4, $5)",
    )
    .bind(id)
    .bind(etab)
    .bind(prenom)
    .bind(regime)
    .bind(naissance)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

async fn foyer(ent: &PgEnt, etab: Uuid, libelle: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(etab)
        .bind(libelle)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

/// Payeur avec compte (la personne est créée par le déclencheur S2-1).
async fn payeur_compte(ent: &PgEnt, etab: Uuid, eleve: Uuid, user: Uuid, foyer: Uuid, part: i16) {
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, est_payeur, part_paiement)
         VALUES ($1, $2, $3, $4, $5, 'mere', true, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .bind(foyer)
    .bind(part)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

/// Payeur sans compte (parent séparé, D-014 / D-020).
async fn payeur_personne(ent: &PgEnt, etab: Uuid, eleve: Uuid, nom: &str, foyer: Uuid, part: i16) {
    let p = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom) VALUES ($1, $2, $3)")
        .bind(p)
        .bind(etab)
        .bind(nom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, foyer_id, lien, est_payeur, part_paiement)
         VALUES ($1, $2, $3, $4, $5, 'pere', true, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(p)
    .bind(foyer)
    .bind(part)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

struct Grille {
    scol: Uuid,
    dp: Uuid,
}

/// Articles et tarifs : scolarité 10 000,01 € (montant impair : arrondis),
/// demi-pension 3 000 €, internat 5 000 € ; scolarité réduite pour un quotient < 500 €.
async fn grille(ent: &PgEnt, c: &LaboCast) -> Grille {
    let (u, r) = compta(c);
    let etab = c.etablissement_id;
    // jeu d'essai d'un établissement antérieur à la 523 : articles « à l'ancienne », qualification non exigée
    crate::tests_finances_f3::etablissement_anterieur(ent, etab).await;
    let art = |code: &str, cat: &str, compte: &str| ArticleBody {
        code: code.into(),
        libelle: format!("Article {code}"),
        categorie: cat.into(),
        compte_produit: Some(compte.into()),
        actif: None,
    };
    let scol = ent
        .enregistrer_article_for_actor(etab, u, r, None, &art("SCOL", "scolarite", "706100"))
        .await
        .unwrap();
    let dp = ent
        .enregistrer_article_for_actor(etab, u, r, None, &art("DP", "restauration", "706200"))
        .await
        .unwrap();
    let int = ent
        .enregistrer_article_for_actor(etab, u, r, None, &art("INT", "internat", "706300"))
        .await
        .unwrap();
    for (article, montant, qf) in [
        (scol.id, 1_000_001, None),
        (scol.id, 600_000, Some((0, 50_000))),
        (dp.id, 300_000, None),
        (int.id, 500_000, None),
    ] {
        ent.creer_tarif_for_actor(
            etab,
            u,
            r,
            &TarifBody {
                annee_scolaire: ANNEE.into(),
                article_id: article,
                niveau: None,
                regime: None,
                qf_min_centimes: qf.map(|q: (i64, i64)| q.0),
                qf_max_centimes: qf.map(|q| q.1),
                montant_annuel_centimes: montant,
            },
        )
        .await
        .unwrap();
    }
    Grille {
        scol: scol.id,
        dp: dp.id,
    }
}

/// Publie `inscription.validee` comme le fait S2-3 (même transaction que la validation).
async fn inscription_validee(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let e = tx
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: types::INSCRIPTION_VALIDEE.into(),
            aggregate: AggregateKind::Eleve,
            aggregate_id: eleve,
            eleve_id: Some(eleve),
            payload: json!({ "eleve_id": eleve, "nature": "admission", "annee_cible": ANNEE }),
            actor_user_id: None,
        })
        .await
        .unwrap();
    tx.commit().await.unwrap();
    e.id
}

async fn lignes_foyer(ent: &PgEnt, etab: Uuid, foyer: Uuid) -> Vec<(String, i64, Option<String>)> {
    sqlx::query_as(
        "SELECT l.source_cle, l.montant_unitaire_centimes * l.quantite, l.categorie
           FROM ent_fac_ligne l JOIN ent_fac_facture f ON f.id = l.facture_id
          WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.type_piece = 'facture'
          ORDER BY l.source_cle",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

async fn brouillons(ent: &PgEnt, etab: Uuid, foyer: Uuid, type_piece: &str) -> Vec<Uuid> {
    sqlx::query_as::<_, (Uuid,)>(
        "SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2
            AND statut = 'brouillon' AND type_piece = $3 ORDER BY created_at",
    )
    .bind(etab)
    .bind(foyer)
    .bind(type_piece)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
    .into_iter()
    .map(|r| r.0)
    .collect()
}

/// Rentrée facturée sans ressaisie : inscription validée → lignes annuelles
/// réparties entre deux foyers payeurs (60/40) au centime ; rejeu, double
/// livraison et génération annuelle après coup ne doublent rien ; émission.
#[tokio::test]
async fn rentree_facturee_multi_payeurs_idempotente() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let g = grille(&ent, &c).await;
    let eleve = eleve(&ent, etab, "Alice", d(2018, 3, 1), "demi_pension").await;
    let (fa, fb) = (
        foyer(&ent, etab, "Foyer A").await,
        foyer(&ent, etab, "Foyer B").await,
    );
    payeur_compte(&ent, etab, eleve, c.parent_lea.user_id, fa, 60).await;
    payeur_personne(&ent, etab, eleve, "Martin", fb, 40).await;

    inscription_validee(&ent, etab, eleve).await;
    let dist = distributeur(&ent, etab);
    dist.distribuer_tout().await.unwrap();

    let la = lignes_foyer(&ent, etab, fa).await;
    let lb = lignes_foyer(&ent, etab, fb).await;
    assert_eq!(la.len(), 2, "scolarité + demi-pension pour A : {la:?}");
    assert_eq!(lb.len(), 2);
    let somme = |l: &[(String, i64, Option<String>)], cat: &str| -> i64 {
        l.iter()
            .filter(|x| x.2.as_deref() == Some(cat))
            .map(|x| x.1)
            .sum()
    };
    // 10 000,01 € × 60 % = 6 000,006 → plus fort reste : A 600 001, B 400 000.
    assert_eq!(somme(&la, "scolarite"), 600_001);
    assert_eq!(somme(&lb, "scolarite"), 400_000);
    assert_eq!(somme(&la, "scolarite") + somme(&lb, "scolarite"), 1_000_001);
    assert_eq!(
        somme(&la, "restauration") + somme(&lb, "restauration"),
        300_000
    );
    assert!(la
        .iter()
        .all(|l| l.0.starts_with(&format!("annuel:{ANNEE}:{eleve}"))));

    // Double distribution, relivraison forcée et rejeu du consommateur : rien de plus.
    dist.distribuer_tout().await.unwrap();
    sqlx::query("DELETE FROM ent_event_traitement WHERE consommateur = $1")
        .bind(CONSOMMATEUR_FACTURATION)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    dist.rejouer_consommateur(CONSOMMATEUR_FACTURATION, etab, 0)
        .await
        .unwrap();
    dist.distribuer_tout().await.unwrap();
    // Génération annuelle directe (même chemin que FIN-02) : rien de plus.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let r = crate::finances::facturer_annee_eleve(
        &mut tx,
        etab,
        ANNEE,
        eleve,
        None,
        None,
        Default::default(),
    )
    .await
    .unwrap()
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!((r.creees, r.deja), (0, 4));
    assert_eq!(lignes_foyer(&ent, etab, fa).await.len(), 2);
    assert_eq!(lignes_foyer(&ent, etab, fb).await.len(), 2);
    assert_eq!(brouillons(&ent, etab, fa, "facture").await.len(), 1);

    // Aperçu de génération : aucune écriture.
    let (u, rl) = compta(&c);
    let ap = ent
        .generer_annee_for_actor(
            etab,
            u,
            rl,
            &GenerationBody {
                annee_scolaire: ANNEE.into(),
                apercu: true,
            },
        )
        .await
        .unwrap();
    assert!(ap.apercu);
    assert_eq!(lignes_foyer(&ent, etab, fa).await.len(), 2);

    // Émission (FIN-03 ★) : numéro continu, échéancier = total, notification au payeur avec compte.
    let pieces = [
        brouillons(&ent, etab, fa, "facture").await,
        brouillons(&ent, etab, fb, "facture").await,
    ]
    .concat();
    let em = ent
        .emettre_for_actor(
            etab,
            u,
            rl,
            &EmissionBody {
                factures: pieces.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(em.emises.len(), 2, "{:?}", em.refus);
    assert!(em
        .emises
        .iter()
        .all(|f| f.numero.starts_with('F') && f.statut == "emise"));
    for f in &em.emises {
        let det = ent
            .facture_detail_for_actor(etab, u, rl, f.id)
            .await
            .unwrap();
        assert_eq!(det.echeances.len(), 10, "10 mois à venir");
        assert_eq!(
            det.echeances
                .iter()
                .map(|e| e.montant_centimes)
                .sum::<i64>(),
            f.total_centimes
        );
    }
    let em2 = ent
        .emettre_for_actor(etab, u, rl, &EmissionBody { factures: pieces })
        .await
        .unwrap();
    assert!(
        em2.emises.is_empty() && em2.refus.len() == 2,
        "réémission refusée"
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.facture'", c.parent_lea.user_id).await,
        1
    );
    let _ = g.scol;
}

/// Prorata d'entrée, fratrie, quotient familial, bourse.
#[tokio::test]
async fn prorata_fratrie_quotient_bourse() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let _g = grille(&ent, &c).await;
    ent.creer_reduction_for_actor(
        etab,
        c.direction.user_id,
        Role::Direction.as_str(),
        &ReductionBody {
            montant_centimes: None,
            annee_scolaire: ANNEE.into(),
            code: "FRAT2".into(),
            libelle: "Fratrie".into(),
            nature: "fratrie".into(),
            rang_min: Some(2),
            taux_bps: 1_000,
            categories: vec!["scolarite".into()],
        },
    )
    .await
    .unwrap();
    let f = foyer(&ent, etab, "Foyer fratrie").await;
    let aine = eleve(&ent, etab, "Aine", d(2015, 1, 1), "externe").await;
    let cadet = eleve(&ent, etab, "Cadet", d(2018, 1, 1), "externe").await;
    payeur_personne(&ent, etab, aine, "Durand", f, 100).await;
    payeur_personne(&ent, etab, cadet, "Durand2", f, 100).await;
    // Quotient < 500 € : tarif réduit de scolarité (600 000).
    sqlx::query(
        "INSERT INTO ent_foyer_quotient (id, etablissement_id, foyer_id, annee_scolaire, quotient_centimes, parts_x100, updated_by_user_id)
         VALUES ($1, $2, $3, $4, 30000, 300, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(f)
    .bind(ANNEE)
    .bind(u)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Bourse acceptée avec procuration, barème 1 200 € (bourses.gerer).
    let bt = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_bourse_type (id, etablissement_id, code, libelle) VALUES ($1, $2, 'NAT', 'Bourse nationale')")
        .bind(bt)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_bourse (id, etablissement_id, eleve_id, bourse_type_id, echelon, avec_procuration, status, date_debut)
         VALUES ($1, $2, $3, $4, '3', true, 'acceptee', '2030-09-01')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(aine)
    .bind(bt)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.poser_bareme_bourse_for_actor(
        etab,
        u,
        r,
        &BaremeBourseBody {
            annee_scolaire: ANNEE.into(),
            bourse_type_id: bt,
            echelon: "3".into(),
            montant_annuel_centimes: 120_000,
        },
    )
    .await
    .unwrap();

    // F0 (FD-12) : deux demi-pensionnaires boursiers — bourse de 1 200 € (≤ restauration 3 000 €,
    // imputée en entier) et de 4 000 € (plafonnée à la restauration : 3 000 €, jamais sur la scolarité).
    sqlx::query(
        "INSERT INTO ent_fin_bourse_bareme (id, etablissement_id, annee_scolaire, bourse_type_id, echelon, montant_annuel_centimes)
         VALUES ($1, $2, $3, $4, '9', 400000)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(ANNEE)
    .bind(bt)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let f_dp = foyer(&ent, etab, "Foyer DP bourse").await;
    let dp_petite = eleve(&ent, etab, "DpPetite", d(2016, 1, 1), "demi_pension").await;
    let dp_grande = eleve(&ent, etab, "DpGrande", d(2016, 2, 2), "demi_pension").await;
    payeur_personne(&ent, etab, dp_petite, "Dupont", f_dp, 100).await;
    payeur_personne(&ent, etab, dp_grande, "Dupont2", f_dp, 100).await;
    for (el, ech) in [(dp_petite, "3"), (dp_grande, "9")] {
        sqlx::query(
            "INSERT INTO ent_eleve_bourse (id, etablissement_id, eleve_id, bourse_type_id, echelon, avec_procuration, status, date_debut)
             VALUES ($1, $2, $3, $4, $5, true, 'acceptee', '2030-09-01')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(el)
        .bind(bt)
        .bind(ech)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let mut tx = ent.pool_verif().begin().await.unwrap();
    for el in [dp_petite, dp_grande] {
        crate::finances::facturer_annee_eleve(
            &mut tx,
            etab,
            ANNEE,
            el,
            None,
            None,
            Default::default(),
        )
        .await
        .unwrap()
        .unwrap();
    }
    tx.commit().await.unwrap();
    let ldp = lignes_foyer(&ent, etab, f_dp).await;
    let bourse_de = |el: Uuid| -> i64 {
        ldp.iter()
            .filter(|x| x.0.contains(&el.to_string()) && x.0.contains(":bourse:"))
            .map(|x| x.1)
            .sum()
    };
    assert_eq!(
        bourse_de(dp_petite),
        -120_000,
        "bourse de 1 200 € imputée en entier sur la restauration"
    );
    assert_eq!(
        bourse_de(dp_grande),
        -300_000,
        "bourse de 4 000 € plafonnée à la restauration (3 000 €)"
    );
    let restauration: i64 = ldp
        .iter()
        .filter(|x| x.2.as_deref() == Some("restauration"))
        .map(|x| x.1)
        .sum();
    let bourses: i64 = ldp
        .iter()
        .filter(|x| x.2.as_deref() == Some("bourse"))
        .map(|x| x.1)
        .sum();
    assert!(
        -bourses <= restauration,
        "FD-12 : bourses ({bourses}) au-delà des lignes de restauration/internat ({restauration})"
    );

    let mut tx = ent.pool_verif().begin().await.unwrap();
    // Aîné : année entière. Cadet : entrée le 20 novembre → 8 mois sur 10.
    crate::finances::facturer_annee_eleve(
        &mut tx,
        etab,
        ANNEE,
        aine,
        None,
        None,
        Default::default(),
    )
    .await
    .unwrap()
    .unwrap();
    crate::finances::facturer_annee_eleve(
        &mut tx,
        etab,
        ANNEE,
        cadet,
        Some(d(2030, 11, 20)),
        None,
        Default::default(),
    )
    .await
    .unwrap()
    .unwrap();
    tx.commit().await.unwrap();
    let l = lignes_foyer(&ent, etab, f).await;
    let ligne = |prefixe: String| -> Vec<i64> {
        l.iter()
            .filter(|x| x.0.starts_with(&prefixe))
            .map(|x| x.1)
            .collect()
    };
    // Aîné : tarif quotient 6 000 € ; pas de fratrie (rang 1) ; F0 (FD-12, règle provisoire) :
    // externe, donc aucune ligne de restauration ni d'internat : la bourse (−1 200 €) n'est
    // plus imputée sur la scolarité.
    assert_eq!(
        l.iter()
            .filter(|x| x.0.contains(&aine.to_string()) && x.2.as_deref() == Some("scolarite"))
            .map(|x| x.1)
            .sum::<i64>(),
        600_000
    );
    assert_eq!(
        ligne(format!("annuel:{ANNEE}:{aine}:bourse")),
        Vec::<i64>::new(),
        "FD-12 : bourse imputée sur la scolarité d'un externe"
    );
    // Cadet : 6 000 € × 8/10 = 4 800 € ; fratrie 10 % = −480 €.
    let cadet_scol: i64 = l
        .iter()
        .filter(|x| x.0.contains(&cadet.to_string()) && x.2.as_deref() == Some("scolarite"))
        .map(|x| x.1)
        .sum();
    assert_eq!(cadet_scol, 480_000);
    let cadet_red: i64 = l
        .iter()
        .filter(|x| x.0.contains(&cadet.to_string()) && x.2.as_deref() == Some("reduction"))
        .map(|x| x.1)
        .sum();
    assert_eq!(cadet_red, -48_000);
    // Montants entiers en centimes partout.
    let (total,): (i64,) = sqlx::query_as(
        "SELECT total_centimes FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(f)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(total, 600_000 + 480_000 - 48_000);
}

/// Changement de régime, sortie, absence prolongée : avoirs exacts, idempotents,
/// imputés à l'émission ; facture + avoirs = dû.
#[tokio::test]
async fn avoirs_regime_sortie_absence() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (du, dr) = direction(&c);
    let g = grille(&ent, &c).await;
    let eleve = eleve(&ent, etab, "Bob", d(2017, 5, 5), "demi_pension").await;
    let (fa, fb) = (
        foyer(&ent, etab, "Foyer A").await,
        foyer(&ent, etab, "Foyer B").await,
    );
    payeur_compte(&ent, etab, eleve, c.parent_lea.user_id, fa, 60).await;
    payeur_personne(&ent, etab, eleve, "Martin", fb, 40).await;
    // Régime mois par mois : la création réelle d'un élève ouvre sa période de régime initiale (`plan_open_initial`) ;
    // ce test insère l'élève en SQL, il pose donc l'historique que la création aurait ouvert (demi-pension dès le
    // 1er janvier 2030), faute de quoi les mois avant le changement seraient « inconnus » et rien n'y serait crédité.
    sqlx::query(
        "INSERT INTO ent_eleve_periode (id, etablissement_id, eleve_id, kind, valeur, date_debut)
         VALUES (gen_random_uuid(), $1, $2, 'regime', 'demi_pension', '2030-01-01')",
    )
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    inscription_validee(&ent, etab, eleve).await;
    let dist = distributeur(&ent, etab);
    dist.distribuer_tout().await.unwrap();
    let factures = [
        brouillons(&ent, etab, fa, "facture").await,
        brouillons(&ent, etab, fb, "facture").await,
    ]
    .concat();
    ent.emettre_for_actor(
        etab,
        u,
        r,
        &EmissionBody {
            factures: factures.clone(),
        },
    )
    .await
    .unwrap();

    // Demi-pension → externe le 15 décembre : sept → déc dus (4 mois sur 10).
    let ev = ent
        .changer_regime_for_actor(
            etab,
            du,
            dr,
            eleve,
            &RegimeBody {
                regime: "externe".into(),
                date_effet: d(2030, 12, 15),
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.changer_regime_for_actor(
            etab,
            du,
            dr,
            eleve,
            &RegimeBody {
                regime: "externe".into(),
                date_effet: d(2030, 12, 15)
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    dist.distribuer_tout().await.unwrap();
    let avoirs_a = brouillons(&ent, etab, fa, "avoir").await;
    assert_eq!(avoirs_a.len(), 1);
    let det = ent
        .facture_detail_for_actor(etab, u, r, avoirs_a[0])
        .await
        .unwrap();
    // DP de A = 180 000 ; dû 4/10 = 72 000 ; avoir 108 000.
    assert_eq!(det.facture.total_centimes, -108_000);
    assert_eq!(det.facture.facture_origine_id, Some(factures[0]));
    // Rejeu de l'événement de régime : rien de plus.
    sqlx::query("DELETE FROM ent_event_traitement WHERE event_id = $1")
        .bind(ev.evenement_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_outbox SET statut = 'a_distribuer' WHERE event_id = $1")
        .bind(ev.evenement_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    dist.distribuer_tout().await.unwrap();
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fac_ligne WHERE facture_id = $1",
            avoirs_a[0]
        )
        .await,
        1
    );

    // Émission des avoirs : imputés sur la facture d'origine (lettrage « avoir »).
    let avoirs = [avoirs_a.clone(), brouillons(&ent, etab, fb, "avoir").await].concat();
    let em = ent
        .emettre_for_actor(etab, u, r, &EmissionBody { factures: avoirs })
        .await
        .unwrap();
    assert_eq!(em.emises.len(), 2, "{:?}", em.refus);
    let fa_det = ent
        .facture_detail_for_actor(etab, u, r, factures[0])
        .await
        .unwrap();
    assert_eq!(fa_det.facture.regle_centimes, 108_000);
    // La pièce imprimée dit à qui elle s'adresse et déduit l'avoir du reste à payer.
    let m = ent.mentions_facture(etab, factures[0]).await.unwrap();
    assert_eq!((m.avoir, m.avoirs_imputes_centimes), (false, 108_000));
    assert!(!m.destinataire.is_empty(), "{m:?}");
    assert_eq!(
        fa_det.facture.reste_centimes,
        fa_det.facture.total_centimes - 108_000
    );

    // Sortie le 10 mars : scolarité sept → mars (7 mois) due.
    ent.enregistrer_sortie_for_actor(
        etab,
        du,
        dr,
        eleve,
        &SortieBody {
            date_sortie: d(2031, 3, 10),
            motif: Some("déménagement".into()),
        },
    )
    .await
    .unwrap();
    dist.distribuer_tout().await.unwrap();
    let avoir_sortie = brouillons(&ent, etab, fa, "avoir").await;
    assert_eq!(avoir_sortie.len(), 1);
    let det = ent
        .facture_detail_for_actor(etab, u, r, avoir_sortie[0])
        .await
        .unwrap();
    // Scolarité A 600 001 : dû 7/10 = 420 000 (arrondi inférieur) ; avoir 180 001.
    // Demi-pension A : déjà ramenée à 72 000 (4 mois) : rien à créditer de plus.
    assert_eq!(det.facture.total_centimes, -180_001);
    assert_eq!(det.lignes.len(), 1);
    let scol_a: i64 = lignes_foyer(&ent, etab, fa)
        .await
        .iter()
        .filter(|x| x.2.as_deref() == Some("scolarite"))
        .map(|x| x.1)
        .sum();
    assert_eq!(
        scol_a + det.facture.total_centimes,
        420_000,
        "facture + avoir = dû exact"
    );
    // Le motif de sortie n'est pas dans l'événement.
    let (payload,): (serde_json::Value,) = sqlx::query_as(
        "SELECT payload FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'eleve.sortie'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(!payload.to_string().contains("déménagement"));

    // Absence prolongée justifiée (remise d'ordre) sur un autre élève demi-pensionnaire.
    let e2 = eleve_dp_facture(&ent, &c, fa).await;
    let abs = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif) VALUES ($1, $2, $3, '2030-10-01', '2030-10-20', (SELECT code FROM ent_absence_motif LIMIT 1))")
        .bind(abs)
        .bind(etab)
        .bind(e2)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mut tx = ent.pool_verif().begin().await.unwrap();
    tx.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: types::ELEVE_ABSENCE_JUSTIFIED.into(),
        aggregate: AggregateKind::Absence,
        aggregate_id: abs,
        eleve_id: Some(e2),
        payload: json!({ "statut": "justifiee" }),
        actor_user_id: None,
    })
    .await
    .unwrap();
    tx.commit().await.unwrap();
    dist.distribuer_tout().await.unwrap();
    let (credit,): (i64,) = sqlx::query_as(
        "SELECT coalesce(sum(montant_unitaire_centimes), 0)::BIGINT FROM ent_fac_ligne
          WHERE etablissement_id = $1 AND source_cle LIKE 'absence:' || $2 || ':%'",
    )
    .bind(etab)
    .bind(abs.to_string())
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    // 3 000 € × 20 jours / 303 jours (1er sept → 30 juin) = 198,01 € (arrondi inférieur).
    assert_eq!(credit, -(300_000_i64 * 20 / 303));
    let _ = g.dp;
}

/// Élève demi-pensionnaire facturé à 100 % au foyer `f`, facture émise.
async fn eleve_dp_facture(ent: &PgEnt, c: &LaboCast, f: Uuid) -> Uuid {
    let etab = c.etablissement_id;
    let (u, r) = compta(c);
    let e = eleve(ent, etab, "Carla", d(2016, 6, 6), "demi_pension").await;
    payeur_personne(ent, etab, e, "Leroy", f, 100).await;
    let mut tx = ent.pool_verif().begin().await.unwrap();
    crate::finances::facturer_annee_eleve(&mut tx, etab, ANNEE, e, None, None, Default::default())
        .await
        .unwrap()
        .unwrap();
    tx.commit().await.unwrap();
    let b = brouillons(ent, etab, f, "facture").await;
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: b })
        .await
        .unwrap();
    e
}

/// SEPA de bout en bout : pré-notification, export pain.008, rejet (frais,
/// re-présentation puis retour au paiement manuel), exécution, règlement
/// manuel et lettrage, relances confirmées, export comptable équilibré.
#[tokio::test]
async fn sepa_rejets_reglements_relances_export() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille(&ent, &c).await;
    // F0 (FD-11) : le compte créancier ne se change qu'au niveau direction ; la compta ne peut pas.
    let (ud, rd) = direction(&c);
    assert!(matches!(
        ent.modifier_parametres_finances_for_actor(
            etab,
            u,
            r,
            &ParametresFinancesBody {
                crediteur_iban: Some("FR1420041010050500013M02606".into()),
                ..Default::default()
            },
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    ent.modifier_parametres_finances_for_actor(
        etab,
        ud,
        rd,
        &ParametresFinancesBody {
            crediteur_nom: Some("Lycée de test".into()),
            crediteur_iban: Some("FR1420041010050500013M02606".into()),
            crediteur_bic: Some("PSSTFRPPXXX".into()),
            crediteur_ics: Some("FR12ZZZ123456".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let eleve = eleve(&ent, etab, "Dora", d(2017, 2, 2), "externe").await;
    let (fa, fb) = (
        foyer(&ent, etab, "Foyer A").await,
        foyer(&ent, etab, "Foyer B").await,
    );
    payeur_compte(&ent, etab, eleve, c.parent_lea.user_id, fa, 50).await;
    payeur_personne(&ent, etab, eleve, "Martin", fb, 50).await;
    // Mandats du jeu de labo révoqués : seul le foyer A de ce test est prélevable.
    exec(
        &ent,
        "UPDATE ent_fac_sepa_mandat SET statut = 'revoke' WHERE etablissement_id = $1",
        &[etab],
    )
    .await;
    let mandat = ent
        .creer_mandat_sepa_for_actor(
            Role::Compta.as_str(),
            u,
            CreerMandatSepa {
                etablissement_id: etab,
                foyer_id: fa,
                rum: format!("RUM-{}", &Uuid::new_v4().simple().to_string()[..10]),
                iban: "FR7630006000011234567890189".into(),
                bic: None,
                titulaire: "Parent A".into(),
                signe_at: Utc::now(),
                actor_user_id: u,
            },
        )
        .await
        .unwrap();
    inscription_validee(&ent, etab, eleve).await;
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let factures = [
        brouillons(&ent, etab, fa, "facture").await,
        brouillons(&ent, etab, fb, "facture").await,
    ]
    .concat();
    ent.emettre_for_actor(
        etab,
        u,
        r,
        &EmissionBody {
            factures: factures.clone(),
        },
    )
    .await
    .unwrap();

    // La facture imprimée porte l'ordre et l'IBAN de l'établissement ; le compte prélevé est signalé (sinon payé deux fois).
    for (id, preleve) in [(factures[0], true), (factures[1], false)] {
        let m = ent.mentions_facture(etab, id).await.unwrap();
        assert_eq!(m.preleve, preleve);
        assert_eq!(
            (m.ordre_cheque.as_deref(), m.iban.as_deref()),
            (Some("Lycée de test"), Some("FR1420041010050500013M02606"))
        );
    }

    // Délai de pré-notification : refusé à J+3.
    let trop_tot = domain_eleve::horloge::jour_paris() + Duration::days(3);
    assert!(matches!(
        ent.preparer_prelevements_for_actor(
            etab,
            u,
            r,
            &PreparationBody {
                date_execution: trop_tot
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let date = d(2030, 9, 30);
    let rap = ent
        .preparer_prelevements_for_actor(
            etab,
            u,
            r,
            &PreparationBody {
                date_execution: date,
            },
        )
        .await
        .unwrap();
    assert_eq!(rap.prelevements_crees, 1, "première échéance de A");
    assert_eq!(rap.prenotifications, 1);
    assert!(
        rap.ecartes
            .iter()
            .any(|e| e.foyer_id == fb && e.motif.contains("mandat")),
        "B sans mandat : écarté"
    );
    let again = ent
        .preparer_prelevements_for_actor(
            etab,
            u,
            r,
            &PreparationBody {
                date_execution: date,
            },
        )
        .await
        .unwrap();
    assert_eq!(again.prelevements_crees, 0, "idempotent");
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.prenotification'", c.parent_lea.user_id).await,
        1
    );
    let prevs = ent
        .prelevements_for_actor(etab, u, r, None, Some(date))
        .await
        .unwrap();
    assert!(
        prevs[0].iban_masque.contains("••••") && !prevs[0].iban_masque.contains("300060000112345")
    );

    // Rien ne part sans créancier validé à deux : ni fichier bancaire, ni CSV.
    for format in [None, Some("csv".to_string())] {
        let refus = ent
            .exporter_prelevements_for_actor(
                etab,
                u,
                r,
                &ExportPrelevementsBody {
                    date_execution: date,
                    format,
                },
            )
            .await
            .unwrap_err();
        assert!(
            format!("{refus:?}").contains("aucun créancier validé"),
            "{refus:?}"
        );
    }
    ent.labo_creancier_valide(etab, "FR1420041010050500013M02606")
        .await
        .unwrap();

    // Export pain.008 : IBAN complet seulement dans le fichier, BIC absent → NOTPROVIDED.
    let (xml, nature) = ent
        .exporter_prelevements_for_actor(
            etab,
            u,
            r,
            &ExportPrelevementsBody {
                date_execution: date,
                format: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(nature, "pain008");
    let xml = String::from_utf8(xml).unwrap();
    // Validation hors suite (xmllint + schéma ISO) : `ENT_PAIN008_SORTIE=/chemin/fichier.xml`.
    if let Ok(chemin) = std::env::var("ENT_PAIN008_SORTIE") {
        std::fs::write(chemin, &xml).unwrap();
    }
    assert!(xml.contains("<NbOfTxs>1</NbOfTxs>"));
    assert!(xml.contains("FR7630006000011234567890189"));
    assert!(xml.contains("<SeqTp>FRST</SeqTp>"));
    assert!(xml.contains("<Othr><Id>NOTPROVIDED</Id></Othr>"));
    assert!(xml.contains(&mandat.rum));
    assert!(matches!(
        ent.exporter_prelevements_for_actor(
            etab,
            u,
            r,
            &ExportPrelevementsBody {
                date_execution: date,
                format: None
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // Rejet AM04 (provision insuffisante) : re-présentation ; F0 (FD-13) : aucun frais facturé.
    let rej = ent
        .traiter_rejet_for_actor(
            etab,
            u,
            r,
            prevs[0].id,
            &RejetBody {
                code: "AM04".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(rej.suite, "representation");
    assert_eq!(rej.frais_centimes, 0);
    assert!(
        rej.facture_frais_id.is_none(),
        "FD-13 : facture de frais émise"
    );
    // La famille voit le rejet sur l'échéance rouverte, tant que rien ne l'a remplacé.
    let rejetees = || async {
        ent.espace_finances_famille(etab, c.parent_lea.user_id)
            .await
            .unwrap()
            .comptes
            .iter()
            .flat_map(|x| &x.echeances)
            .filter_map(|e| e.echeance.rejet_suite.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rejetees().await,
        ["representation"],
        "sera présenté à nouveau, rien à payer"
    );
    assert!(matches!(
        ent.traiter_rejet_for_actor(
            etab,
            u,
            r,
            prevs[0].id,
            &RejetBody {
                code: "AM04".into()
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.traiter_rejet_for_actor(
            etab,
            u,
            r,
            prevs[0].id,
            &RejetBody {
                code: "ZZ99".into()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.rejet'", c.parent_lea.user_id).await,
        1
    );
    // Échéance rouverte : re-présentée (présentation 2), sans facture de frais.
    let rap2 = ent
        .preparer_prelevements_for_actor(
            etab,
            u,
            r,
            &PreparationBody {
                date_execution: date,
            },
        )
        .await
        .unwrap();
    assert_eq!(rap2.prelevements_crees, 1, "échéance rejetée seulement");
    let prevs2: Vec<PrelevementDto> = ent
        .prelevements_for_actor(etab, u, r, Some("prevu".into()), Some(date))
        .await
        .unwrap();
    assert!(prevs2.iter().any(|p| p.presentation == 2));
    assert!(
        rejetees().await.is_empty(),
        "un nouveau prélèvement est en cours"
    );
    ent.exporter_prelevements_for_actor(
        etab,
        u,
        r,
        &ExportPrelevementsBody {
            date_execution: date,
            format: Some("csv".into()),
        },
    )
    .await
    .unwrap();
    // Second rejet : seuil atteint (2) → retour au paiement manuel.
    let p2 = prevs2.iter().find(|p| p.presentation == 2).unwrap();
    let rej2 = ent
        .traiter_rejet_for_actor(
            etab,
            u,
            r,
            p2.id,
            &RejetBody {
                code: "AM04".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(rej2.suite, "manuel");
    assert_eq!(rejetees().await, ["manuel"], "second rejet : à régler");
    let compte_a = ent.compte_foyer_for_actor(etab, u, r, fa).await.unwrap();
    assert_eq!(compte_a.mode_paiement, "manuel");
    let rap3 = ent
        .preparer_prelevements_for_actor(
            etab,
            u,
            r,
            &PreparationBody {
                date_execution: d(2030, 10, 30),
            },
        )
        .await
        .unwrap();
    assert_eq!(rap3.prelevements_crees, 0);
    assert!(rap3
        .ecartes
        .iter()
        .any(|e| e.foyer_id == fa && e.motif == "paiement manuel" && !e.retour_propose));
    // Nouveau compte bancaire : le retour au prélèvement est proposé, pas fait d'office.
    exec(
        &ent,
        "UPDATE ent_fac_sepa_mandat SET statut = 'revoke' WHERE etablissement_id = $1",
        &[etab],
    )
    .await;
    ent.creer_mandat_sepa_for_actor(
        Role::Compta.as_str(),
        u,
        CreerMandatSepa {
            etablissement_id: etab,
            foyer_id: fa,
            rum: format!("RUM-{}", &Uuid::new_v4().simple().to_string()[..10]),
            iban: "FR7630006000011234567890189".into(),
            bic: None,
            titulaire: "Parent A".into(),
            signe_at: Utc::now(),
            actor_user_id: u,
        },
    )
    .await
    .unwrap();
    let rap4 = ent
        .preparer_prelevements_for_actor(
            etab,
            u,
            r,
            &PreparationBody {
                date_execution: d(2030, 10, 30),
            },
        )
        .await
        .unwrap();
    assert_eq!(rap4.prelevements_crees, 0);
    assert!(rap4
        .ecartes
        .iter()
        .any(|e| e.foyer_id == fa && e.retour_propose));

    // Règlement manuel de B (chèque) : facture soldée, lettrée ; trop-perçu au crédit.
    let fb_total = ent
        .facture_detail_for_actor(etab, u, r, factures[1])
        .await
        .unwrap()
        .facture
        .total_centimes;
    let reg = ent
        .enregistrer_reglement_for_actor(
            etab,
            u,
            r,
            &ReglementBody {
                foyer_id: fb,
                montant_centimes: fb_total + 1_000,
                moyen: "cheque".into(),
                reference: Some("CHQ 123".into()),
                recu_le: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(reg.non_impute_centimes, 1_000);
    assert!(reg.imputations[0].lettrage.is_some());
    let compte_b = ent.compte_foyer_for_actor(etab, u, r, fb).await.unwrap();
    assert_eq!(compte_b.solde_centimes, 0);
    assert_eq!(compte_b.credit_centimes, 1_000);

    // Relances : échéance de A en retard de 40 jours → palier 2 (30 j) proposé ; jamais avant l'échéance.
    let aucune = ent.proposer_relances_for_actor(etab, u, r).await.unwrap();
    assert!(aucune.proposees.is_empty(), "aucune échéance passée");
    exec_corrige(&ent, "UPDATE ent_fac_echeance SET date_echeance = (now() - interval '40 days')::date WHERE facture_id = $1 AND rang = 1", &[factures[0]]).await;
    let rel = ent.proposer_relances_for_actor(etab, u, r).await.unwrap();
    assert_eq!(rel.proposees.len(), 1);
    assert_eq!(rel.proposees[0].palier, 2);
    assert!(
        ent.proposer_relances_for_actor(etab, u, r)
            .await
            .unwrap()
            .proposees
            .is_empty(),
        "pas de doublon"
    );
    // Rien n'est envoyé avant confirmation humaine.
    let avant = compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.relance'", c.parent_lea.user_id).await;
    assert_eq!(avant, 0);
    let conf = ent
        .decider_relance_au(
            etab,
            u,
            r,
            rel.proposees[0].id,
            true,
            crate::tests_finances::jour_de_relance(),
        )
        .await
        .unwrap();
    assert_eq!(conf.statut, "envoyee");
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.relance'", c.parent_lea.user_id).await,
        1
    );
    assert!(matches!(
        ent.decider_relance_for_actor(etab, u, r, rel.proposees[0].id, false)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // Export comptable : période close seulement, équilibré, chaque pièce une fois.
    let hier = domain_eleve::horloge::jour_paris() - Duration::days(1);
    assert!(matches!(
        ent.exporter_comptabilite_for_actor(
            etab,
            u,
            r,
            &ExportComptableBody {
                debut: hier,
                fin: domain_eleve::horloge::jour_paris()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    exec_corrige(&ent, "UPDATE ent_fac_facture SET emise_at = now() - interval '1 day' WHERE etablissement_id = $1 AND emise_at IS NOT NULL", &[etab]).await;
    exec_corrige(&ent, "UPDATE ent_fac_encaissement SET encaisse_at = now() - interval '1 day' WHERE etablissement_id = $1 AND encaisse_at > now() - interval '1 day'", &[etab]).await;
    let exp = ent
        .exporter_comptabilite_for_actor(
            etab,
            u,
            r,
            &ExportComptableBody {
                debut: hier - Duration::days(5),
                fin: hier,
            },
        )
        .await
        .unwrap();
    assert_eq!(exp.total_debit_centimes, exp.total_credit_centimes);
    assert!(exp.nb_ecritures >= 6);
    let contenu = exp.contenu.unwrap();
    assert!(contenu.starts_with(crate::finances_calcul::ENTETE_ECRITURES));
    assert!(
        contenu.contains("|706100|"),
        "compte de produit de l'article"
    );
    assert!(
        !contenu.contains("FR7630006000011234567890189"),
        "aucun IBAN dans la comptabilité"
    );
    assert_eq!(exp.empreinte.len(), 64);
    assert!(matches!(
        ent.exporter_comptabilite_for_actor(
            etab,
            u,
            r,
            &ExportComptableBody {
                debut: hier - Duration::days(5),
                fin: hier
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // CG0 (KD-01) : le fichier est conservé et re-téléchargeable à l'identique.
    let relu = ent
        .export_comptable_contenu_for_actor(etab, u, r, exp.id)
        .await
        .unwrap();
    assert_eq!(relu.empreinte, exp.empreinte);
    assert_eq!(relu.contenu.as_deref(), Some(contenu.as_str()));
    // CG0 (KD-05) : tiers lisibles, plus de « F » + UUID.
    assert!(contenu.contains("|C000001|"), "tiers lisible");
    // CG0 (R-CG14) : annulation tracée (motif obligatoire), puis ré-export avec numérotation continue.
    assert!(matches!(
        ent.annuler_export_comptable_for_actor(etab, u, r, exp.id, "x")
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let annule = ent
        .annuler_export_comptable_for_actor(etab, u, r, exp.id, "fichier perdu chez le cabinet")
        .await
        .unwrap();
    assert!(annule.annule_le.is_some());
    assert!(matches!(
        ent.annuler_export_comptable_for_actor(etab, u, r, exp.id, "fichier perdu chez le cabinet")
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let second = ent
        .exporter_comptabilite_for_actor(
            etab,
            u,
            r,
            &ExportComptableBody {
                debut: hier - Duration::days(5),
                fin: hier,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        second.nb_ecritures, exp.nb_ecritures,
        "mêmes pièces ré-exportées"
    );
    let premier_num = |c: &str| -> u32 {
        c.lines()
            .nth(1)
            .unwrap()
            .split('|')
            .nth(2)
            .unwrap()
            .parse()
            .unwrap()
    };
    assert!(
        premier_num(second.contenu.as_deref().unwrap()) > premier_num(&contenu),
        "la numérotation continue d'un export à l'autre"
    );

    // Espace famille : le payeur A voit ses pièces émises, IBAN masqué, paiement en ligne désactivé.
    let fam = ent
        .espace_finances_famille(etab, c.parent_lea.user_id)
        .await
        .unwrap();
    let compte = fam
        .comptes
        .iter()
        .find(|x| x.foyer_id == fa)
        .expect("compte du foyer A");
    assert!(
        fam.comptes.iter().all(|x| x.foyer_id != fb),
        "foyer B (autre payeur) invisible"
    );
    assert!(compte.factures.iter().all(|f| f.statut != "brouillon"));
    assert!(!compte.echeances.is_empty());
    assert!(compte.mandats[0].iban_masque.starts_with("FR76"));
    assert!(!serde_json::to_string(&fam)
        .unwrap()
        .contains("300060000112345"));
    assert!(!fam.paiement_en_ligne.unwrap().actif);
    // Un autre parent ne voit pas ce foyer.
    let autre = ent
        .espace_finances_famille(etab, c.parent_tom.user_id)
        .await
        .unwrap();
    assert!(autre
        .comptes
        .iter()
        .all(|c| c.foyer_id != fa && c.foyer_id != fb));
}

/// Droits (moteur D-017) et isolation entre établissements.
#[tokio::test]
async fn droits_et_isolation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let _g = grille(&ent, &c).await;
    let e = eleve(&ent, etab, "Eva", d(2017, 7, 7), "externe").await;
    let f = foyer(&ent, etab, "Foyer E").await;
    payeur_personne(&ent, etab, e, "Petit", f, 100).await;
    let mut tx = ent.pool_verif().begin().await.unwrap();
    crate::finances::facturer_annee_eleve(&mut tx, etab, ANNEE, e, None, None, Default::default())
        .await
        .unwrap()
        .unwrap();
    tx.commit().await.unwrap();
    let facture = brouillons(&ent, etab, f, "facture").await[0];

    // Lecture et gestion : comptabilité, administratif, direction ; refus prof, CPE, parent.
    for (user, role) in [
        (c.compta.user_id, Role::Compta),
        (c.direction.user_id, Role::Direction),
    ] {
        ent.factures_for_actor(etab, user, role.as_str(), None, None, None)
            .await
            .unwrap();
    }
    // F1 (R-F23) : l'administratif n'a plus `facturation.lire` (guichet seulement, vue d'un compte à la fois).
    for (user, role) in [
        (c.administratif.user_id, Role::Administratif),
        (c.prof.user_id, Role::Prof),
        (c.cpe.user_id, Role::Cpe),
        (c.parent_lea.user_id, Role::Parent),
    ] {
        assert!(matches!(
            ent.factures_for_actor(etab, user, role.as_str(), None, None, None)
                .await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.emettre_for_actor(
                etab,
                user,
                role.as_str(),
                &EmissionBody {
                    factures: vec![facture]
                }
            )
            .await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.preparer_prelevements_for_actor(
                etab,
                user,
                role.as_str(),
                &PreparationBody {
                    date_execution: d(2030, 9, 30)
                }
            )
            .await,
            Err(EntDbError::Forbidden)
        ));
    }
    // Régime / sortie : `eleves.gerer` (pas la comptabilité).
    assert!(matches!(
        ent.changer_regime_for_actor(
            etab,
            u,
            r,
            e,
            &RegimeBody {
                regime: "interne".into(),
                date_effet: d(2030, 10, 1)
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));

    // Autre établissement : rien de A n'est visible ni modifiable.
    let c2 = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let (u2, r2) = compta(&c2);
    assert!(ent
        .facture_detail_for_actor(c2.etablissement_id, u2, r2, facture)
        .await
        .is_err());
    let em = ent
        .emettre_for_actor(
            c2.etablissement_id,
            u2,
            r2,
            &EmissionBody {
                factures: vec![facture],
            },
        )
        .await;
    assert!(
        em.is_err(),
        "facture d'un autre établissement : introuvable"
    );
    assert!(ent
        .compte_foyer_for_actor(c2.etablissement_id, u2, r2, f)
        .await
        .is_err());
    assert!(ent
        .factures_for_actor(c2.etablissement_id, u2, r2, None, None, None)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != facture));
    let (du2, dr2) = direction(&c2);
    assert!(ent
        .changer_regime_for_actor(
            c2.etablissement_id,
            du2,
            dr2,
            e,
            &RegimeBody {
                regime: "interne".into(),
                date_effet: d(2030, 10, 1)
            }
        )
        .await
        .is_err());
    // Événement forgé dans B citant l'élève de A : aucune ligne. Depuis la clé composée d'E0
    // (migration 240), la base refuse déjà la publication elle-même.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let forge = tx
        .publier(MetierEventDraft {
            etablissement_id: c2.etablissement_id,
            type_name: types::INSCRIPTION_VALIDEE.into(),
            aggregate: AggregateKind::Eleve,
            aggregate_id: e,
            eleve_id: Some(e),
            payload: json!({ "eleve_id": e, "annee_cible": ANNEE }),
            actor_user_id: None,
        })
        .await;
    assert!(forge.is_err(), "événement inter-établissements accepté");
    drop(tx);
    distributeur(&ent, c2.etablissement_id)
        .distribuer_tout()
        .await
        .unwrap();
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_fac_facture WHERE etablissement_id = $1 AND origine = 'annuelle'", c2.etablissement_id).await,
        0
    );
    // Brouillons invisibles des familles même payeuses.
    payeur_compte(&ent, etab, e, c.parent_tom.user_id, f, 0).await;
    let fam = ent
        .espace_finances_famille(etab, c.parent_tom.user_id)
        .await
        .unwrap();
    assert!(fam
        .comptes
        .iter()
        .flat_map(|c| &c.factures)
        .all(|x| x.statut != "brouillon"));
}

/// RLS (migrations 100 et 206) : sous un rôle applicatif non propriétaire en
/// mode strict, les tables S2-9 ne montrent que l'établissement posé par TenantTx.
#[tokio::test]
async fn rls_tables_finances() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille(&ent, &c).await;
    ent.modifier_parametres_finances_for_actor(
        etab,
        u,
        r,
        &ParametresFinancesBody {
            jours_prenotification: Some(15),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    // Toutes les tables ent_fin_* portent la politique.
    let (sans,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM pg_tables t WHERE t.schemaname = 'public' AND t.tablename LIKE 'ent_fin\\_%'
            AND NOT EXISTS (SELECT 1 FROM pg_policies p WHERE p.tablename = t.tablename AND p.policyname = 'ent_rls_etablissement')",
    )
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(sans, 0, "table ent_fin_* sans politique RLS");

    let url = std::env::var("ENT_DATABASE_URL").unwrap();
    const ROLE: &str = "ent_rls_fin";
    for sql in [
        format!("DO $$ BEGIN CREATE ROLE {ROLE} LOGIN PASSWORD 'rls' NOSUPERUSER NOBYPASSRLS; EXCEPTION WHEN duplicate_object THEN NULL; END $$"),
        format!("GRANT USAGE ON SCHEMA public TO {ROLE}"),
        format!("GRANT SELECT, INSERT ON ent_fin_parametres, ent_fin_article, ent_fin_tarif TO {ROLE}"),
        format!("ALTER ROLE {ROLE} SET app.rls_strict = 'on'"),
    ] {
        sqlx::query(&sql).execute(ent.pool_verif()).await.unwrap();
    }
    let mut url = url::Url::parse(&url).unwrap();
    url.set_username(ROLE).unwrap();
    url.set_password(Some("rls")).unwrap();
    let app = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(url.as_str())
        .await
        .unwrap();
    use crate::tenant_tx::{RlsMode, TenantTx};
    // Sans établissement posé (mode strict) : rien.
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_article")
        .fetch_one(&app)
        .await
        .unwrap();
    assert_eq!(n, 0);
    // Établissement A : ses articles ; établissement B : aucun.
    let mut tx = TenantTx::begin_mode(&app, etab, RlsMode::Strict)
        .await
        .unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_article")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(n, 3);
    tx.commit().await.unwrap();
    let autre = Uuid::new_v4();
    let mut tx = TenantTx::begin_mode(&app, autre, RlsMode::Strict)
        .await
        .unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_tarif")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(n, 0);
    // Écriture pour un autre établissement que celui posé : refusée (WITH CHECK).
    let r = sqlx::query("INSERT INTO ent_fin_parametres (etablissement_id) VALUES ($1)")
        .bind(Uuid::new_v4())
        .execute(&mut *tx)
        .await;
    assert!(r.is_err(), "écriture hors établissement refusée par la RLS");
}

/// Socle 48, lot CG1c : les faits émis des socles 24 et 25 deviennent des écritures en brouillard, une fois, équilibrées, sur un
/// tiers « famille » sans nom (`C000…`) ; rejouer ne change rien.
#[tokio::test]
async fn faits_finances_comptabilises_une_fois() {
    use crate::tests_paie_rh1::{donner, SEC};
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let _g = grille(&ent, &c).await;
    let eleve = eleve(&ent, etab, "Alice", d(2018, 3, 1), "demi_pension").await;
    let fa = foyer(&ent, etab, "Foyer A").await;
    payeur_compte(&ent, etab, eleve, c.parent_lea.user_id, fa, 100).await;
    inscription_validee(&ent, etab, eleve).await;
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let (u, rl) = compta(&c);
    let pieces = brouillons(&ent, etab, fa, "facture").await;
    let em = ent
        .emettre_for_actor(etab, u, rl, &EmissionBody { factures: pieces })
        .await
        .unwrap();
    assert_eq!(em.emises.len(), 1, "{:?}", em.refus);
    let total = em.emises[0].total_centimes;

    // Sans entité comptable : refus net, aucune écriture.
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
    let aujourd_hui = domain_eleve::horloge::jour_paris();
    let periode = ent_types::comptabilite::ComptabiliserFinancesBody {
        du: aujourd_hui - Duration::days(2),
        au: aujourd_hui + Duration::days(2),
    };
    assert!(ent
        .cg_comptabiliser_finances_a(etab, sec, SEC, &periode, Utc::now())
        .await
        .is_err());

    // Entité et exercice couvrant le jour du test.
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
        Utc::now(),
    )
    .await
    .unwrap();
    let annee = aujourd_hui.format("%Y").to_string().parse::<i32>().unwrap();
    let ex = ent
        .cg_ouvrir_exercice_a(
            etab,
            sec,
            SEC,
            &ent_types::comptabilite::OuvrirExerciceBody {
                du: d(annee, 1, 1),
                au: d(annee, 12, 31),
            },
            Utc::now(),
        )
        .await
        .unwrap();

    let r1 = ent
        .cg_comptabiliser_finances_a(etab, sec, SEC, &periode, Utc::now())
        .await
        .unwrap();
    // La base de labo est partagée : d'autres tests peuvent avoir émis des pièces le même jour ; on contrôle la nôtre.
    assert!(r1.factures >= 1 && r1.refuses.is_empty(), "{r1:?}");
    let ecritures = ent
        .cg_ecritures_a(etab, sec, SEC, ex.id, Some("brouillard"), None)
        .await
        .unwrap();
    let nos: Vec<_> = ecritures
        .iter()
        .filter(|e| {
            e.origine_type.as_deref() == Some("facture_famille") && e.total_centimes == total
        })
        .collect();
    assert!(!nos.is_empty());
    let e = nos[0];
    let debit: i64 = e.lignes.iter().map(|l| l.debit_centimes).sum();
    let credit: i64 = e.lignes.iter().map(|l| l.credit_centimes).sum();
    assert_eq!((debit, credit), (total, total));
    let tiers = e
        .lignes
        .iter()
        .find_map(|l| l.tiers_numero.clone())
        .expect("tiers famille");
    assert!(
        tiers.starts_with('C') && tiers.len() == 7,
        "numéro lisible, sans nom : {tiers}"
    );
    // L'échéance de la créance est la première de l'échéancier de la facture ; les autres lignes n'en ont pas.
    let (posee, attendue, autres): (Option<NaiveDate>, Option<NaiveDate>, i64) = sqlx::query_as(
        "SELECT max(l.echeance), (SELECT min(x.date_echeance) FROM ent_fac_echeance x WHERE x.facture_id = $2), \
                count(*) FILTER (WHERE l.echeance IS NOT NULL AND l.tiers_id IS NULL) \
           FROM ent_cg_ecriture_ligne l JOIN ent_cg_ecriture e ON e.id = l.ecriture_id \
          WHERE l.etablissement_id = $1 AND e.origine_type = 'facture_famille' AND e.origine_id = $2",
    )
    .bind(etab)
    .bind(em.emises[0].id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert!(
        posee.is_some() && posee == attendue && autres == 0,
        "{posee:?} {attendue:?} {autres}"
    );

    // Règlement par chèque : une écriture de plus ; la facture n'est pas recomptabilisée.
    let reg = ent
        .enregistrer_reglement_for_actor(
            etab,
            u,
            rl,
            &ReglementBody {
                foyer_id: fa,
                montant_centimes: total,
                moyen: "cheque".into(),
                reference: None,
                recu_le: None,
            },
        )
        .await
        .unwrap();
    let r2 = ent
        .cg_comptabiliser_finances_a(etab, sec, SEC, &periode, Utc::now())
        .await
        .unwrap();
    assert!(r2.encaissements >= 1 && r2.refuses.is_empty(), "{r2:?}");
    let avant = ent
        .cg_ecritures_a(etab, sec, SEC, ex.id, None, None)
        .await
        .unwrap()
        .len();
    let r3 = ent
        .cg_comptabiliser_finances_a(etab, sec, SEC, &periode, Utc::now())
        .await
        .unwrap();
    assert!(r3.refuses.is_empty(), "{r3:?}");
    // Rejouer ne recrée rien de ce qui est déjà comptabilisé (d'autres tests peuvent seulement en ajouter).
    assert!(
        ent.cg_ecritures_a(etab, sec, SEC, ex.id, None, None)
            .await
            .unwrap()
            .len()
            >= avant
    );
    assert_eq!(
        r3.factures + r3.avoirs + r3.encaissements + r3.rejets,
        (ent.cg_ecritures_a(etab, sec, SEC, ex.id, None, None)
            .await
            .unwrap()
            .len()
            - avant) as i64
    );
    // Règlement annulé : l'écriture inverse (tiers au débit, chèques à encaisser au crédit), une seule fois.
    ent.annuler_reglement_for_actor(
        etab,
        u,
        rl,
        reg.id,
        &ent_types::paiements_reglement::AnnulerReglementBody {
            nature: "erreur_saisie".into(),
            motif: "saisi deux fois".into(),
        },
    )
    .await
    .unwrap();
    for _ in 0..2 {
        let r4 = ent
            .cg_comptabiliser_finances_a(etab, sec, SEC, &periode, Utc::now())
            .await
            .unwrap();
        assert!(r4.refuses.is_empty(), "{r4:?}");
        let ecritures = ent
            .cg_ecritures_a(etab, sec, SEC, ex.id, None, None)
            .await
            .unwrap();
        let sens = |t: &str| {
            let v: Vec<_> = ecritures
                .iter()
                .filter(|e| e.origine_type.as_deref() == Some(t) && e.total_centimes == total)
                .collect();
            assert_eq!(v.len(), 1, "{t}");
            let l = v[0]
                .lignes
                .iter()
                .find(|l| l.tiers_numero.is_some())
                .expect("ligne du tiers");
            (l.debit_centimes, l.credit_centimes)
        };
        assert_eq!(sens("encaissement_cheque"), (0, total));
        assert_eq!(sens("annulation_encaissement_cheque"), (total, 0));
    }
    // Droit : la lecture seule ne comptabilise pas.
    assert!(ent
        .cg_comptabiliser_finances_a(etab, c.prof.user_id, "prof", &periode, Utc::now())
        .await
        .is_err());
}

/// Socle 26, lot B3 : l'accord d'un dossier de bourse (`mode = deduction`) se déduit de la facture ; un dossier en mode
/// `famille` ne déduit rien ; l'ancienne source (`ent_eleve_bourse`) se tait dès qu'un dossier existe pour l'année.
#[tokio::test]
async fn b3_accord_du_dossier_deduit_de_la_facture_sans_double_source() {
    use crate::bourses_b0::{AccorderDossier, CreerCampagne, OuvrirDossier};
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let _g = grille(&ent, &c).await;
    let bt = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_bourse_type (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Bourse B3')")
        .bind(bt)
        .bind(etab)
        .bind(format!("B3{}", &bt.simple().to_string()[..8]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // Barème de l'ancienne source : 4 000 € ; l'accord du dossier : 1 200 €.
    ent.poser_bareme_bourse_for_actor(
        etab,
        u,
        r,
        &BaremeBourseBody {
            annee_scolaire: ANNEE.into(),
            bourse_type_id: bt,
            echelon: "4".into(),
            montant_annuel_centimes: 400_000,
        },
    )
    .await
    .unwrap();
    let f = foyer(&ent, etab, "Foyer B3").await;
    let deduit = eleve(&ent, etab, "B3Deduit", d(2016, 1, 1), "demi_pension").await;
    let famille = eleve(&ent, etab, "B3Famille", d(2016, 2, 2), "demi_pension").await;
    payeur_personne(&ent, etab, deduit, "Martin", f, 100).await;
    payeur_personne(&ent, etab, famille, "Martin2", f, 100).await;
    for el in [deduit, famille] {
        sqlx::query(
            "INSERT INTO ent_eleve_bourse (id, etablissement_id, eleve_id, bourse_type_id, echelon, avec_procuration, status, date_debut)
             VALUES ($1, $2, $3, $4, '4', true, 'acceptee', '2030-09-01')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(el)
        .bind(bt)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let camp = ent
        .bourses_campagne_creer_for_actor(
            etab,
            u,
            r,
            CreerCampagne {
                annee_scolaire: ANNEE.into(),
                libelle: "B3".into(),
                ouverture: jour,
                cloture_prevue: jour + Duration::days(30),
            },
        )
        .await
        .unwrap();
    for (el, mode, montant) in [
        (deduit, "deduction", 120_000),
        (famille, "famille", 120_000),
    ] {
        let dos = ent
            .bourses_dossier_ouvrir_for_actor(
                etab,
                u,
                r,
                OuvrirDossier {
                    campagne_id: camp.id,
                    eleve_id: el,
                    reference_externe: None,
                },
            )
            .await
            .unwrap();
        ent.bourses_dossier_accorder_for_actor(
            etab,
            u,
            r,
            dos.id,
            AccorderDossier {
                version: dos.version,
                echelon: 3,
                montant_annuel_centimes: montant,
                mode_versement: mode.into(),
            },
        )
        .await
        .unwrap();
    }
    let mut tx = ent.pool_verif().begin().await.unwrap();
    for el in [deduit, famille] {
        crate::finances::facturer_annee_eleve(
            &mut tx,
            etab,
            ANNEE,
            el,
            None,
            None,
            Default::default(),
        )
        .await
        .unwrap()
        .unwrap();
    }
    tx.commit().await.unwrap();
    let l = lignes_foyer(&ent, etab, f).await;
    let bourse_de = |el: Uuid| -> i64 {
        l.iter()
            .filter(|x| x.0.contains(&el.to_string()) && x.0.contains(":bourse:"))
            .map(|x| x.1)
            .sum()
    };
    assert_eq!(
        bourse_de(deduit),
        -120_000,
        "l'accord du dossier (1 200 €) fait seul foi, pas le barème de l'ancienne source (4 000 €)"
    );
    assert_eq!(
        bourse_de(famille),
        0,
        "mode famille : rien n'est déduit de la facture (versement : lot B4)"
    );

    // B4 : accord supérieur à la restauration facturée → reliquat porté une seule fois en crédit « excédent de bourse ».
    // La cantine facturée ne couvre que la moitié de l'accord.
    sqlx::query(
        "UPDATE ent_fac_ligne SET montant_unitaire_centimes = -60000
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND source_cle LIKE '%:bourse:%'",
    )
    .bind(etab)
    .bind(deduit)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', numero = 'B3-' || left(id::text, 8), emise_at = now()
                  WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'brouillon'")
        .bind(etab)
        .bind(f)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r1 = ent
        .bourses_reliquats_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap();
    let ligne = r1
        .iter()
        .find(|x| x.foyer_id == Some(f))
        .expect("un reliquat");
    assert_eq!(ligne.deduit_centimes, 60_000);
    assert_eq!(ligne.reliquat_centimes, 60_000);
    let dossier = ligne.dossier_id;
    assert!(
        ent.bourses_reliquat_crediter_au(etab, u, r, ANNEE, dossier, d(2031, 3, 1))
            .await
            .is_err(),
        "pas avant la fin de l'année facturée"
    );
    // Parti en janvier : l'accord annuel n'est plus dû en entier, rien ne se crédite tout seul.
    let sortie = |j: Option<NaiveDate>| {
        sqlx::query("UPDATE ent_eleve SET date_sortie = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(deduit)
            .bind(j)
            .execute(ent.pool_verif())
    };
    sortie(Some(d(2031, 1, 15))).await.unwrap();
    let parti = ent
        .bourses_reliquats_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap();
    let parti = parti.iter().find(|x| x.dossier_id == dossier).unwrap();
    assert!(parti.foyer_id.is_none() && parti.a_la_main.is_some());
    assert!(ent
        .bourses_reliquat_crediter_au(etab, u, r, ANNEE, dossier, d(2031, 7, 2))
        .await
        .is_err());
    sortie(None).await.unwrap();
    let r2 = ent
        .bourses_reliquat_crediter_au(etab, u, r, ANNEE, dossier, d(2031, 7, 2))
        .await
        .unwrap();
    let apres = r2.iter().find(|x| x.dossier_id == dossier).unwrap();
    assert_eq!(
        (apres.deja_credite_centimes, apres.reliquat_centimes),
        (60_000, 0)
    );
    assert!(ent
        .bourses_reliquat_crediter_au(etab, u, r, ANNEE, dossier, d(2031, 7, 3))
        .await
        .is_err());
}

/// Socle 26, BA0 (BD-01) : la section « bourses » du dossier exige `bourses.gerer`, jamais le secrétariat seul.
#[test]
fn ba0_bd01_role_bourses_discret() {
    assert!(PgEnt::role_can_manage_bourses("direction"));
    assert!(!PgEnt::role_can_manage_bourses("parent"));
    assert!(!PgEnt::role_can_manage_bourses("eleve"));
}

/// Socle 26, BA0 (BD-04) : deux foyers payeurs → aucune ligne de bourse répartie, une tâche à la comptabilité.
#[tokio::test]
async fn ba0_bd04_bourse_deux_foyers_payeurs() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let _g = grille(&ent, &c).await;
    let bt = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_bourse_type (id, etablissement_id, code, libelle) VALUES ($1, $2, 'NAT', 'Bourse nationale')")
        .bind(bt)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_fin_bourse_bareme (id, etablissement_id, annee_scolaire, bourse_type_id, echelon, montant_annuel_centimes)
         VALUES ($1, $2, $3, $4, '3', 120000)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(ANNEE)
    .bind(bt)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let f1 = foyer(&ent, etab, "Foyer A bourse").await;
    let f2 = foyer(&ent, etab, "Foyer B bourse").await;
    let el = eleve(&ent, etab, "DeuxFoyers", d(2016, 1, 1), "demi_pension").await;
    payeur_personne(&ent, etab, el, "ParentA", f1, 50).await;
    payeur_personne(&ent, etab, el, "ParentB", f2, 50).await;
    sqlx::query(
        "INSERT INTO ent_eleve_bourse (id, etablissement_id, eleve_id, bourse_type_id, echelon, avec_procuration, status, date_debut)
         VALUES ($1, $2, $3, $4, '3', true, 'acceptee', '2030-09-01')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(el)
    .bind(bt)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut tx = ent.pool_verif().begin().await.unwrap();
    crate::finances::facturer_annee_eleve(&mut tx, etab, ANNEE, el, None, None, Default::default())
        .await
        .unwrap()
        .unwrap();
    tx.commit().await.unwrap();
    for f in [f1, f2] {
        let l = lignes_foyer(&ent, etab, f).await;
        assert!(
            !l.iter().any(|x| x.0.contains(":bourse:")),
            "aucune bourse répartie entre deux foyers"
        );
    }
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_fin_tache WHERE etablissement_id = $1 AND eleve_id = $2 AND nature = 'part_non_couverte' AND categorie = 'bourse'",
    )
    .bind(etab)
    .bind(el)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1, "une tâche « bénéficiaire à désigner » ouverte");
}

/// Notifications des modules récents : un règlement enregistré prévient le payeur (reçu) dans l'ENT **et** par les canaux externes
/// (e-mail, push), en enveloppe neutre (aucun montant sur un écran verrouillé), une seule fois même si la requête est rejouée.
#[tokio::test]
async fn un_reglement_enregistre_envoie_un_recu_au_payeur_par_tous_les_canaux() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = &cast;
    let etab = c.etablissement_id;
    let (u, r) = compta(c);
    let eleve = eleve(&ent, etab, "Rita", d(2017, 2, 2), "externe").await;
    let f = foyer(&ent, etab, "Foyer reçu").await;
    payeur_compte(&ent, etab, eleve, c.parent_lea.user_id, f, 100).await;
    let corps = ReglementBody {
        foyer_id: f,
        montant_centimes: 5_000,
        moyen: "especes".into(),
        reference: None,
        recu_le: None,
    };
    ent.enregistrer_reglement_for_actor(etab, u, r, &corps)
        .await
        .unwrap();
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.recu'", c.parent_lea.user_id).await,
        1,
        "reçu dans l'ENT"
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_notification_envoi WHERE destinataire_user_id = $1 AND kind = 'fin.recu' AND canal = 'email'", c.parent_lea.user_id).await,
        1,
        "reçu par e-mail"
    );
    // Aucun montant dans le texte stocké ni dans l'enveloppe externe.
    let (titre, texte): (String, String) = sqlx::query_as("SELECT titre, corps FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.recu'")
        .bind(c.parent_lea.user_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(!titre.contains('€') && !texte.contains('€') && !texte.contains("50"));
    assert!(crate::notifications::canal_externe_neutre("fin.recu"));
    assert!(crate::notifications::canal_externe_neutre("fin.rejet"));
    assert!(crate::notifications::canal_externe_neutre(
        "paiements.mandat_invitation"
    ));
    assert!(!crate::notifications::canal_externe_neutre(
        "compta.bap_a_donner"
    ));
    // Un second règlement est un autre fait : un second reçu.
    ent.enregistrer_reglement_for_actor(etab, u, r, &corps)
        .await
        .unwrap();
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.recu'", c.parent_lea.user_id).await,
        2
    );
}

/// Une relance confirmée après un paiement ne part pas avec le montant figé à la proposition : montant recalculé, et
/// relance annulée (ni message ni frais) si plus rien n'est en retard.
#[tokio::test]
async fn relance_recalculee_au_moment_de_l_envoi() {
    let Some((ent, c)) = labo().await else {
        return;
    };
    let _g = grille(&ent, &c).await;
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let eleve = eleve(&ent, etab, "Lea", d(2018, 3, 1), "externe").await;
    let fa = foyer(&ent, etab, "Foyer A").await;
    payeur_compte(&ent, etab, eleve, c.parent_lea.user_id, fa, 100).await;
    inscription_validee(&ent, etab, eleve).await;
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let facture = brouillons(&ent, etab, fa, "facture").await[0];
    ent.emettre_for_actor(
        etab,
        u,
        r,
        &EmissionBody {
            factures: vec![facture],
        },
    )
    .await
    .unwrap();
    exec_corrige(&ent, "UPDATE ent_fac_echeance SET date_echeance = (now() - interval '40 days')::date WHERE facture_id = $1 AND rang = 1", &[facture]).await;
    let rel = ent.proposer_relances_for_actor(etab, u, r).await.unwrap();
    assert_eq!(rel.proposees.len(), 1);
    let (id, du) = (rel.proposees[0].id, rel.proposees[0].montant_du_centimes);

    let regler = |montant: i64| ReglementBody {
        foyer_id: fa,
        montant_centimes: montant,
        moyen: "cheque".into(),
        reference: Some("CHQ 1".into()),
        recu_le: None,
    };
    // Tout le retard est réglé après la proposition : rien ne part.
    ent.enregistrer_reglement_for_actor(etab, u, r, &regler(du))
        .await
        .unwrap();
    let conf = ent
        .decider_relance_au(etab, u, r, id, true, jour_de_relance())
        .await
        .unwrap();
    assert_eq!(conf.statut, "annulee");
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.relance'", c.parent_lea.user_id).await,
        0
    );
}

/// La sortie saisie au dossier élève (scolarité) crédite la facture comme celle saisie en finances : les deux chemins
/// publient `eleve.sortie` avec des clés différentes (`date_sortie`, `date`).
#[tokio::test]
async fn sortie_saisie_au_dossier_prise_en_compte_par_la_facture() {
    let Some((ent, c)) = labo().await else {
        return;
    };
    let _g = grille(&ent, &c).await;
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let eleve = eleve(&ent, etab, "Noa", d(2018, 3, 1), "externe").await;
    let fa = foyer(&ent, etab, "Foyer A").await;
    payeur_compte(&ent, etab, eleve, c.parent_lea.user_id, fa, 100).await;
    inscription_validee(&ent, etab, eleve).await;
    let dist = distributeur(&ent, etab);
    dist.distribuer_tout().await.unwrap();
    let facture = brouillons(&ent, etab, fa, "facture").await[0];
    ent.emettre_for_actor(
        etab,
        u,
        r,
        &EmissionBody {
            factures: vec![facture],
        },
    )
    .await
    .unwrap();
    // Sortie aujourd'hui, avant le début de l'année facturée : toute la scolarité est à créditer.
    ent.cloturer_scolarisation(
        Role::Administratif.as_str(),
        crate::scolarite::ClotureScolarisation {
            etablissement_id: etab,
            eleve_id: eleve,
            date_sortie: domain_eleve::horloge::jour_paris(),
            motif: domain_eleve::MotifSortie::Demenagement,
            motif_libre: None,
            destination: Default::default(),
            exeat_document_id: None,
            acteur: Some(c.administratif.user_id),
        },
    )
    .await
    .unwrap();
    dist.distribuer_tout().await.unwrap();
    assert_eq!(
        brouillons(&ent, etab, fa, "avoir").await.len(),
        1,
        "avoir de sortie"
    );
}

/// Gestes, brouillons à jour, avoir après émission, contrôles et crédits (points EQ009, 032, 033, 042, 045).
#[tokio::test]
async fn automatismes_gestes_brouillons_controles_credits() {
    use ent_types::finances_auto::*;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let _g = grille(&ent, &c).await;
    let f = foyer(&ent, etab, "Foyer gestes").await;
    let e = eleve(&ent, etab, "Geste", d(2015, 1, 1), "externe").await;
    payeur_personne(&ent, etab, e, "Martin", f, 100).await;
    inscription_validee(&ent, etab, e).await;
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let total = |f: Uuid| {
        let ent = &ent;
        async move {
            lignes_foyer(ent, etab, f)
                .await
                .iter()
                .map(|l| l.1)
                .sum::<i64>()
        }
    };
    let plein = total(f).await;
    assert!(plein > 0, "{plein}");

    // Geste de 100 € : sous le seuil, actif tout de suite ; le brouillon baisse d'autant, sans doublon à la passe suivante.
    let geste = |m: i64| ExceptionBody {
        annee_scolaire: ANNEE.into(),
        eleve_id: Some(e),
        foyer_id: None,
        categorie: "scolarite".into(),
        montant_centimes: Some(m),
        taux_bps: None,
        du: None,
        au: None,
        motif: "Accord du chef d'établissement".into(),
    };
    let x = ent
        .creer_exception_for_actor(etab, u, r, &geste(10_000))
        .await
        .unwrap();
    assert_eq!(x.statut, "active");
    assert_eq!(total(f).await, plein - 10_000);
    ent.finances_passe(etab, true).await.unwrap();
    ent.finances_passe(etab, true).await.unwrap();
    assert_eq!(total(f).await, plein - 10_000);
    // Au-dessus du seuil : à valider par la direction, sans effet avant.
    let gros = ent
        .creer_exception_for_actor(etab, u, r, &geste(50_000))
        .await
        .unwrap();
    assert_eq!(gros.statut, "a_valider");
    assert_eq!(total(f).await, plein - 10_000);
    let (du, dr) = direction(&c);
    // Les boutons de décision ne sont proposés qu'à qui peut décider.
    for (qui, role, attendu) in [(u, r, false), (du, dr, true)] {
        let l = ent
            .exceptions_facturation_for_actor(etab, qui, role, None)
            .await
            .unwrap();
        assert_eq!(
            l.iter().find(|x| x.id == gros.id).unwrap().decidable,
            attendu,
            "{role}"
        );
    }
    ent.decider_exception_for_actor(etab, du, dr, gros.id, "refuser")
        .await
        .unwrap();
    ent.decider_exception_for_actor(etab, u, r, x.id, "arreter")
        .await
        .unwrap();
    assert_eq!(total(f).await, plein);

    // Geste après émission : un avoir en brouillon, jamais une facture négative.
    let pieces = brouillons(&ent, etab, f, "facture").await;
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: pieces })
        .await
        .unwrap();
    ent.creer_exception_for_actor(etab, u, r, &geste(12_000))
        .await
        .unwrap();
    assert!(brouillons(&ent, etab, f, "facture").await.is_empty());
    let avoirs = brouillons(&ent, etab, f, "avoir").await;
    assert_eq!(avoirs.len(), 1);
    ent.finances_passe(etab, true).await.unwrap();
    assert_eq!(brouillons(&ent, etab, f, "avoir").await.len(), 1);

    // Contrôles : l'élève facturé n'est pas signalé ; un présent sans facture l'est, puis déclaré normal.
    let oublie = eleve(&ent, etab, "Oublie", d(2014, 1, 1), "externe").await;
    let lire = || ent.controles_facturation_for_actor(etab, u, r, Some(ANNEE.into()));
    let signales = lire().await.unwrap();
    assert!(
        signales
            .iter()
            .any(|s| s.eleve_id == oublie && s.code == "sans_facture"),
        "{signales:?}"
    );
    assert!(!signales
        .iter()
        .any(|s| s.eleve_id == e && s.code == "sans_facture"));
    ent.declarer_controle_normal_for_actor(
        etab,
        u,
        r,
        &ControleNormalBody {
            annee_scolaire: ANNEE.into(),
            eleve_id: oublie,
            code: "sans_facture".into(),
            motif: "Invité".into(),
        },
    )
    .await
    .unwrap();
    assert!(!lire()
        .await
        .unwrap()
        .iter()
        .any(|s| s.eleve_id == oublie && s.code == "sans_facture"));

    // Crédit : le trop-perçu d'un foyer est proposé sur sa facture suivante et déduit une fois validé.
    let tri = ent.tri_brouillons_for_actor(etab, u, r).await.unwrap();
    assert!(
        tri.iter()
            .any(|t| t.foyer_id == f && t.type_piece == "avoir"),
        "{tri:?}"
    );
    let avoir = avoirs[0];
    ent.emettre_for_actor(
        etab,
        u,
        r,
        &EmissionBody {
            factures: vec![avoir],
        },
    )
    .await
    .unwrap();
    assert!(ent
        .credits_deductibles_for_actor(etab, u, r)
        .await
        .unwrap()
        .is_empty());
}

/// La passe de nuit garde un brouillon mis de côté, ne touche pas une ligne qu'un avoir de départ porte déjà, et les petits
/// gestes cumulés passent par la direction.
#[tokio::test]
async fn passe_de_facturation_cas_limites() {
    use ent_types::finances_auto::*;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let _g = grille(&ent, &c).await;
    let mut dossiers = Vec::new();
    for nom in ["Reste", "Part"] {
        let f = foyer(&ent, etab, &format!("Foyer {nom}")).await;
        let e = eleve(&ent, etab, nom, d(2015, 1, 1), "externe").await;
        payeur_personne(&ent, etab, e, nom, f, 100).await;
        inscription_validee(&ent, etab, e).await;
        dossiers.push((e, f));
    }
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let (reste, part) = (dossiers[0], dossiers[1]);
    let avant = lignes_foyer(&ent, etab, reste.1)
        .await
        .iter()
        .map(|l| l.1)
        .sum::<i64>();
    let piece = brouillons(&ent, etab, reste.1, "facture").await[0];
    ent.mettre_de_cote_for_actor(etab, u, r, piece, true)
        .await
        .unwrap();
    exec_corrige(&ent, "UPDATE ent_eleve_scolarisation SET date_sortie = '2031-01-15' WHERE eleve_id = $1 AND date_sortie IS NULL", &[part.0]).await;
    {
        let mut tx = ent.fin_tx(etab).await.unwrap();
        crate::finances::facturer_sortie(
            &mut tx,
            etab,
            part.0,
            d(2031, 1, 15),
            Uuid::new_v4(),
            None,
            crate::outbox::Causalite::default(),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }
    assert_eq!(brouillons(&ent, etab, part.1, "avoir").await.len(), 1);
    // Les deux brouillons ne correspondent plus au tarif.
    for (e, _) in &dossiers {
        exec_corrige(&ent, "UPDATE ent_fac_ligne SET montant_unitaire_centimes = montant_unitaire_centimes + 100 WHERE eleve_id = $1 AND source_cle LIKE 'annuel:%'", &[*e]).await;
    }
    ent.finances_passe(etab, true).await.unwrap();
    // Recalculé dans le même brouillon, toujours de côté.
    assert_eq!(
        lignes_foyer(&ent, etab, reste.1)
            .await
            .iter()
            .map(|l| l.1)
            .sum::<i64>(),
        avant
    );
    let tri = ent.tri_brouillons_for_actor(etab, u, r).await.unwrap();
    assert!(
        tri.iter().any(|t| t.id == piece && t.mise_de_cote),
        "{tri:?}"
    );
    // L'élève parti garde sa facture et son avoir.
    assert_eq!(brouillons(&ent, etab, part.1, "avoir").await.len(), 1);
    assert_eq!(brouillons(&ent, etab, part.1, "facture").await.len(), 1);

    let geste = ExceptionBody {
        annee_scolaire: ANNEE.into(),
        eleve_id: Some(reste.0),
        foyer_id: None,
        categorie: "scolarite".into(),
        montant_centimes: Some(10_000),
        taux_bps: None,
        du: None,
        au: None,
        motif: "Geste commercial".into(),
    };
    assert_eq!(
        ent.creer_exception_for_actor(etab, u, r, &geste)
            .await
            .unwrap()
            .statut,
        "active"
    );
    assert_eq!(
        ent.creer_exception_for_actor(etab, u, r, &geste)
            .await
            .unwrap()
            .statut,
        "a_valider"
    );

    let une = DeductionChoisie {
        piece: "avoir".into(),
        piece_id: piece,
        facture_id: piece,
    };
    let double = DeductionsBody {
        deductions: vec![une.clone(), une],
    };
    assert!(ent
        .deduire_credits_for_actor(etab, u, r, &double)
        .await
        .is_err());
}

/// Une relance proposée disparaît, avec sa raison, dès que la somme est réglée (EQ004), et un foyer en pause n'est plus
/// proposé (EQ014).
#[tokio::test]
async fn relance_reglee_annulee_et_pause() {
    use ent_types::finances_auto::PauseRelanceBody;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let _g = grille(&ent, &c).await;
    let f = foyer(&ent, etab, "Foyer relance").await;
    let e = eleve(&ent, etab, "Retard", d(2015, 1, 1), "externe").await;
    payeur_personne(&ent, etab, e, "Petit", f, 100).await;
    inscription_validee(&ent, etab, e).await;
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let pieces = brouillons(&ent, etab, f, "facture").await;
    ent.emettre_for_actor(
        etab,
        u,
        r,
        &EmissionBody {
            factures: pieces.clone(),
        },
    )
    .await
    .unwrap();
    // Toutes les échéances sont passées.
    exec_corrige(&ent, "UPDATE ent_fac_echeance SET date_echeance = (now() - interval '60 days')::date WHERE facture_id = $1", &[pieces[0]]).await;
    let pause = PauseRelanceBody {
        foyer_id: f,
        jusqu_au: d(2099, 1, 1),
        motif: "Arrangement en cours".into(),
    };
    ent.mettre_en_pause_for_actor(etab, u, r, &pause)
        .await
        .unwrap();
    let rien = ent.proposer_relances_for_actor(etab, u, r).await.unwrap();
    assert!(!rien.proposees.iter().any(|p| p.foyer_id == f), "{rien:?}");
    let pauses = ent.pauses_relances_for_actor(etab, u, r).await.unwrap();
    ent.lever_pause_for_actor(etab, u, r, pauses[0].id)
        .await
        .unwrap();
    let proposees = ent
        .proposer_relances_for_actor(etab, u, r)
        .await
        .unwrap()
        .proposees;
    let relance = proposees
        .iter()
        .find(|p| p.foyer_id == f)
        .expect("relance proposée");
    ent.enregistrer_reglement_for_actor(
        etab,
        u,
        r,
        &ReglementBody {
            foyer_id: f,
            montant_centimes: relance.montant_du_centimes + 5_000,
            moyen: "virement".into(),
            reference: None,
            recu_le: None,
        },
    )
    .await
    .unwrap();
    let apres = ent.relances_for_actor(etab, u, r, None).await.unwrap();
    assert_eq!(
        apres.iter().find(|p| p.id == relance.id).unwrap().statut,
        "annulee"
    );
}

/// Tarif corrigé à la main (raison affichée, retour à la grille), écart après émission préparé en brouillon, et accord du
/// foyer avant de déduire une avance.
#[tokio::test]
async fn forcage_ecart_apres_emission_et_accord_credit() {
    use ent_types::finances_auto::*;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let _g = grille(&ent, &c).await;
    let f = foyer(&ent, etab, "Foyer force").await;
    let e = eleve(&ent, etab, "Forcee", d(2015, 1, 1), "externe").await;
    payeur_personne(&ent, etab, e, "Petit", f, 100).await;
    inscription_validee(&ent, etab, e).await;
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let pieces = brouillons(&ent, etab, f, "facture").await;
    ent.emettre_for_actor(
        etab,
        u,
        r,
        &EmissionBody {
            factures: pieces.clone(),
        },
    )
    .await
    .unwrap();

    let avant = ent
        .tarifs_retenus_for_actor(etab, u, r, ANNEE, e)
        .await
        .unwrap();
    let t = avant
        .iter()
        .find(|t| t.montant_annuel_centimes.is_some())
        .expect("un tarif retenu")
        .clone();
    assert!(t.forcage_id.is_none() && !t.raison.is_empty(), "{t:?}");
    assert!(ent
        .ecarts_facturation_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap()
        .is_empty());

    let moitie = t.montant_annuel_centimes.unwrap() / 2;
    let body = TarifForceBody {
        annee_scolaire: ANNEE.into(),
        eleve_id: e,
        article_id: t.article_id,
        montant_annuel_centimes: moitie,
        motif: "Accord de la direction".into(),
    };
    // Une telle baisse dépasse le seuil : la comptabilité seule ne peut pas la saisir, la direction si.
    assert!(
        ent.forcer_tarif_for_actor(etab, u, r, &body).await.is_err(),
        "seuil de direction contourné"
    );
    let sans = ent
        .tarifs_retenus_for_actor(etab, u, r, ANNEE, e)
        .await
        .unwrap();
    assert!(
        sans.iter().all(|x| x.forcage_id.is_none()),
        "rien ne reste d'une correction refusée"
    );
    let (dir_u, dir_r) = (c.direction.user_id, "direction");
    ent.forcer_tarif_for_actor(etab, dir_u, dir_r, &body)
        .await
        .unwrap();
    // Sous le seuil, la comptabilité corrige elle-même (100 € de moins que la grille).
    let petit = TarifForceBody {
        montant_annuel_centimes: t.montant_annuel_centimes.unwrap() - 10_000,
        ..body.clone()
    };
    ent.retirer_forcage_for_actor(
        etab,
        u,
        r,
        ent.tarifs_retenus_for_actor(etab, u, r, ANNEE, e)
            .await
            .unwrap()
            .iter()
            .find_map(|x| x.forcage_id)
            .unwrap(),
    )
    .await
    .unwrap();
    ent.forcer_tarif_for_actor(etab, u, r, &petit)
        .await
        .unwrap();
    ent.forcer_tarif_for_actor(etab, dir_u, dir_r, &body)
        .await
        .unwrap();
    let apres = ent
        .tarifs_retenus_for_actor(etab, u, r, ANNEE, e)
        .await
        .unwrap();
    let t2 = apres.iter().find(|x| x.article_id == t.article_id).unwrap();
    assert_eq!(t2.montant_annuel_centimes, Some(moitie));
    assert!(t2.raison.starts_with("Corrigé à la main"), "{t2:?}");

    let ecarts = ent
        .ecarts_facturation_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap();
    let ecart = ecarts
        .iter()
        .find(|x| x.eleve_id == e && x.article_id == t.article_id)
        .expect("écart");
    assert!(ecart.ecart_centimes < 0 && !ecart.a_la_main, "{ecart:?}");
    let choix = RegularisationsBody {
        annee_scolaire: ANNEE.into(),
        ecarts: vec![EcartChoisi {
            eleve_id: e,
            article_id: ecart.article_id,
            foyer_id: ecart.foyer_id,
        }],
    };
    assert_eq!(
        ent.preparer_regularisations_for_actor(etab, u, r, &choix)
            .await
            .unwrap(),
        1
    );
    let apres = ent
        .ecarts_facturation_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap();
    assert!(
        apres.iter().any(|x| x.eleve_id == e && x.prepare),
        "{apres:?}"
    );
    // Préparer une seconde fois refait le même brouillon, sans le doubler.
    assert_eq!(
        ent.preparer_regularisations_for_actor(etab, u, r, &choix)
            .await
            .unwrap(),
        1
    );
    let avoirs = brouillons(&ent, etab, f, "avoir").await;
    assert_eq!(avoirs.len(), 1, "{avoirs:?}");
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: avoirs })
        .await
        .unwrap();
    assert!(ent
        .ecarts_facturation_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap()
        .is_empty());

    // Retour à la grille : un complément est proposé.
    ent.retirer_forcage_for_actor(etab, u, r, t2.forcage_id.unwrap())
        .await
        .unwrap();
    let retour = ent
        .ecarts_facturation_for_actor(etab, u, r, ANNEE)
        .await
        .unwrap();
    assert!(
        retour
            .iter()
            .any(|x| x.eleve_id == e && x.ecart_centimes > 0),
        "{retour:?}"
    );

    // Accord : demandé par l'établissement, une avance n'est plus déductible sans lui.
    let mut reglages = ent
        .reglages_facturation_auto_for_actor(etab, u, r)
        .await
        .unwrap();
    assert!(!reglages.accord_payeur_credit);
    reglages.accord_payeur_credit = true;
    ent.modifier_reglages_facturation_auto_for_actor(etab, u, r, &reglages)
        .await
        .unwrap();
    assert!(ent
        .accords_credit_for_actor(etab, u, r)
        .await
        .unwrap()
        .is_empty());
    ent.noter_accord_credit_for_actor(
        etab,
        u,
        r,
        &AccordCreditBody {
            foyer_id: f,
            donne: true,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.accords_credit_for_actor(etab, u, r)
            .await
            .unwrap()
            .len(),
        1
    );
    ent.noter_accord_credit_for_actor(
        etab,
        u,
        r,
        &AccordCreditBody {
            foyer_id: f,
            donne: false,
        },
    )
    .await
    .unwrap();
    assert!(ent
        .accords_credit_for_actor(etab, u, r)
        .await
        .unwrap()
        .is_empty());
}

/// Repas au réel : brouillons d'une période par foyer, sans doubler le forfait ni une période déjà facturée.
#[tokio::test]
async fn repas_au_reel_d_une_periode_par_foyer() {
    use ent_types::finances_auto::RepasPeriodeBody;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    // Les repas sont forcément passés : l'année en cours, et non celle du jeu d'essai.
    const AN: &str = "2026-2027";
    let _g = grille(&ent, &c).await;
    let art = ent
        .enregistrer_article_for_actor(
            etab,
            u,
            r,
            None,
            &ArticleBody {
                code: "REPAS".into(),
                libelle: "Repas au self".into(),
                categorie: "restauration".into(),
                compte_produit: Some("706200".into()),
                actif: None,
            },
        )
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_fin_article SET unite = 'repas' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(art.id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.creer_tarif_for_actor(
        etab,
        u,
        r,
        &TarifBody {
            annee_scolaire: AN.into(),
            article_id: art.id,
            niveau: None,
            regime: None,
            qf_min_centimes: None,
            qf_max_centimes: None,
            montant_annuel_centimes: 450,
        },
    )
    .await
    .unwrap();
    let (dp,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fin_article WHERE etablissement_id = $1 AND code = 'DP'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.creer_tarif_for_actor(
        etab,
        u,
        r,
        &TarifBody {
            annee_scolaire: AN.into(),
            article_id: dp,
            niveau: None,
            regime: None,
            qf_min_centimes: None,
            qf_max_centimes: None,
            montant_annuel_centimes: 90_000,
        },
    )
    .await
    .unwrap();
    let f = foyer(&ent, etab, "Foyer repas").await;
    let externe = eleve(&ent, etab, "Externe", d(2015, 1, 1), "externe").await;
    let demi = eleve(&ent, etab, "Forfait", d(2015, 1, 1), "demi_pension").await;
    for e in [externe, demi] {
        payeur_personne(&ent, etab, e, "Payeur", f, 100).await;
    }
    let midi = ent
        .list_repas_activites(etab)
        .await
        .unwrap()
        .into_iter()
        .next()
        .expect("un service")
        .id;
    for e in [externe, demi] {
        for jour in [d(2026, 10, 5), d(2026, 10, 6), d(2026, 10, 7)] {
            sqlx::query(
                "INSERT INTO ent_repas_passage (id, etablissement_id, eleve_id, activite_id, jour, badge_empreinte, source)
                 VALUES (gen_random_uuid(), $1, $2, $3, $4, 'h1:' || encode(sha256($5::text::bytea), 'hex'), 'manuel')",
            )
            .bind(etab)
            .bind(e)
            .bind(midi)
            .bind(jour)
            .bind(e)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        }
    }
    let mut b = RepasPeriodeBody {
        annee_scolaire: AN.into(),
        article_id: art.id,
        du: d(2026, 10, 1),
        au: d(2026, 10, 31),
        exclus: Vec::new(),
        apercu: true,
    };
    let vu = ent.repas_periode_for_actor(etab, u, r, &b).await.unwrap();
    assert_eq!((vu.total_centimes, vu.posees), (1_350, 0), "{vu:?}");
    let forfait = vu.lignes.iter().find(|l| l.eleve_id == demi).unwrap();
    assert!(
        forfait
            .ecarte
            .as_deref()
            .is_some_and(|m| m.starts_with("Au forfait")),
        "{vu:?}"
    );
    assert!(
        brouillons(&ent, etab, f, "facture").await.is_empty(),
        "l'aperçu n'écrit rien"
    );

    b.apercu = false;
    assert_eq!(
        ent.repas_periode_for_actor(etab, u, r, &b)
            .await
            .unwrap()
            .posees,
        1
    );
    // Préparer à nouveau la même période refait le brouillon sans le doubler.
    assert_eq!(
        ent.repas_periode_for_actor(etab, u, r, &b)
            .await
            .unwrap()
            .posees,
        1
    );
    let pieces = brouillons(&ent, etab, f, "facture").await;
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    // Une période qui chevauche n'est pas facturée deux fois.
    b.du = d(2026, 10, 6);
    let second = ent.repas_periode_for_actor(etab, u, r, &b).await.unwrap();
    assert_eq!((second.total_centimes, second.posees), (0, 0), "{second:?}");

    // Délai de paiement réglable par la direction : l'échéance de la facture ponctuelle le suit (30 jours sans réglage).
    let (ud, rd) = direction(&c);
    let delai = |j: i16| ParametresFinancesBody {
        delai_echeance_famille_jours: Some(j),
        ..Default::default()
    };
    assert!(ent
        .modifier_parametres_finances_for_actor(etab, ud, rd, &delai(366))
        .await
        .is_err());
    let regle = ent
        .modifier_parametres_finances_for_actor(etab, ud, rd, &delai(45))
        .await
        .unwrap();
    assert_eq!(regle.delai_echeance_famille_jours, 45);
    let em = ent
        .emettre_for_actor(etab, u, r, &EmissionBody { factures: pieces })
        .await
        .unwrap();
    assert_eq!(em.emises.len(), 1, "{:?}", em.refus);
    let dates: Vec<(NaiveDate,)> = sqlx::query_as("SELECT date_echeance FROM ent_fac_echeance WHERE etablissement_id = $1 AND facture_id = $2")
        .bind(etab)
        .bind(em.emises[0].id)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        dates,
        vec![(domain_eleve::horloge::jour_paris() + Duration::days(45),)]
    );
    ent.modifier_parametres_finances_for_actor(etab, ud, rd, &delai(30))
        .await
        .unwrap();
}

/// Un chèque arrivé après la préparation réduit puis retire la ligne : rien de déjà réglé ne part à la banque.
#[tokio::test]
async fn prelevement_reduit_ou_retire_apres_un_reglement() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    grille(&ent, &c).await;
    let creancier = ParametresFinancesBody {
        crediteur_nom: Some("Lycée de test".into()),
        crediteur_iban: Some("FR1420041010050500013M02606".into()),
        crediteur_ics: Some("FR12ZZZ123456".into()),
        ..Default::default()
    };
    ent.modifier_parametres_finances_for_actor(etab, ud, rd, &creancier)
        .await
        .unwrap();
    let e = eleve(&ent, etab, "Ines", d(2017, 3, 3), "externe").await;
    let f = foyer(&ent, etab, "Foyer prélevé").await;
    payeur_compte(&ent, etab, e, c.parent_lea.user_id, f, 100).await;
    exec(
        &ent,
        "UPDATE ent_fac_sepa_mandat SET statut = 'revoke' WHERE etablissement_id = $1",
        &[etab],
    )
    .await;
    ent.creer_mandat_sepa_for_actor(
        Role::Compta.as_str(),
        u,
        CreerMandatSepa {
            etablissement_id: etab,
            foyer_id: f,
            rum: format!("RUM-{}", &Uuid::new_v4().simple().to_string()[..10]),
            iban: "FR7630006000011234567890189".into(),
            bic: None,
            titulaire: "Parent".into(),
            signe_at: Utc::now(),
            actor_user_id: u,
        },
    )
    .await
    .unwrap();
    inscription_validee(&ent, etab, e).await;
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let factures = brouillons(&ent, etab, f, "facture").await;
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures })
        .await
        .unwrap();
    let date = d(2030, 9, 30);
    ent.preparer_prelevements_for_actor(
        etab,
        u,
        r,
        &PreparationBody {
            date_execution: date,
        },
    )
    .await
    .unwrap();
    assert!(ent
        .controler_lot_for_actor(etab, u, r, date)
        .await
        .unwrap()
        .is_empty());
    let prevu = ent
        .prelevements_for_actor(etab, u, r, None, Some(date))
        .await
        .unwrap();
    let montant: i64 = prevu
        .iter()
        .filter(|p| p.foyer_id == f)
        .map(|p| p.montant_centimes)
        .sum();
    assert!(montant > 1_000);
    let cheque = |m: i64| ReglementBody {
        foyer_id: f,
        montant_centimes: m,
        moyen: "cheque".into(),
        reference: None,
        recu_le: None,
    };
    ent.enregistrer_reglement_for_actor(etab, u, r, &cheque(1_000))
        .await
        .unwrap();
    let ecarts = ent.controler_lot_for_actor(etab, u, r, date).await.unwrap();
    assert_eq!(
        ecarts
            .iter()
            .map(|x| x.montant_centimes - x.nouveau_centimes)
            .sum::<i64>(),
        1_000
    );
    ent.enregistrer_reglement_for_actor(etab, u, r, &cheque(montant))
        .await
        .unwrap();
    let ecarts = ent.controler_lot_for_actor(etab, u, r, date).await.unwrap();
    assert!(ecarts.iter().all(|x| x.nouveau_centimes == 0));
    let export = ExportPrelevementsBody {
        date_execution: date,
        format: Some("csv".into()),
    };
    ent.labo_creancier_valide(etab, "FR7630006000011234567890189")
        .await
        .unwrap();
    assert!(matches!(
        ent.exporter_prelevements_for_actor(etab, u, r, &export)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let apres = ent
        .prelevements_for_actor(etab, u, r, Some("prevu".into()), Some(date))
        .await
        .unwrap();
    assert!(
        apres.iter().all(|p| p.foyer_id != f),
        "ligne retirée du lot"
    );
}

/// Lot annoncé seul au jour choisi : rien n'est créé ni envoyé aux familles, une seule annonce par mois, et une famille
/// reportée sort du lot.
#[tokio::test]
async fn lot_annonce_sans_rien_creer_et_famille_reportee() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (ud, rd) = direction(&c);
    grille(&ent, &c).await;
    let e = eleve(&ent, etab, "Noa", d(2017, 3, 3), "externe").await;
    let f = foyer(&ent, etab, "Foyer du lot").await;
    payeur_compte(&ent, etab, e, c.parent_lea.user_id, f, 100).await;
    exec(
        &ent,
        "UPDATE ent_fac_sepa_mandat SET statut = 'revoke' WHERE etablissement_id = $1",
        &[etab],
    )
    .await;
    ent.creer_mandat_sepa_for_actor(
        Role::Compta.as_str(),
        u,
        CreerMandatSepa {
            etablissement_id: etab,
            foyer_id: f,
            rum: format!("RUM-{}", &Uuid::new_v4().simple().to_string()[..10]),
            iban: "FR7630006000011234567890189".into(),
            bic: None,
            titulaire: "Parent".into(),
            signe_at: Utc::now(),
            actor_user_id: u,
        },
    )
    .await
    .unwrap();
    inscription_validee(&ent, etab, e).await;
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let factures = brouillons(&ent, etab, f, "facture").await;
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures })
        .await
        .unwrap();
    let mut reglages = ent
        .reglages_facturation_auto_for_actor(etab, u, r)
        .await
        .unwrap();
    assert_eq!(reglages.lot_prelevement_jour, None, "coupé par défaut");
    let jour = d(2030, 9, 10);
    assert!(!ent.annoncer_lot_prelevement(etab, jour).await.unwrap());
    reglages.lot_prelevement_jour = Some(5);
    ent.modifier_reglages_facturation_auto_for_actor(etab, ud, rd, &reglages)
        .await
        .unwrap();
    assert!(
        !ent.annoncer_lot_prelevement(etab, d(2030, 9, 4))
            .await
            .unwrap(),
        "avant le jour"
    );
    assert!(ent.annoncer_lot_prelevement(etab, jour).await.unwrap());
    assert!(
        !ent.annoncer_lot_prelevement(etab, d(2030, 9, 11))
            .await
            .unwrap(),
        "une fois par mois"
    );
    assert!(ent
        .prelevements_for_actor(etab, u, r, None, None)
        .await
        .unwrap()
        .iter()
        .all(|p| p.foyer_id != f));
    let avant = compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.prenotification'", c.parent_lea.user_id).await;
    let date = PreparationBody {
        date_execution: d(2030, 10, 30),
    };
    let apercu = ent
        .apercu_prelevements_for_actor(etab, u, r, &date)
        .await
        .unwrap();
    assert!(apercu
        .lignes
        .iter()
        .any(|l| l.foyer_id == f && l.montant_centimes > 0));
    assert_eq!(avant, compter(&ent, "SELECT count(*) FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'fin.prenotification'", c.parent_lea.user_id).await);
    let report = ReportLotBody {
        foyer_id: f,
        jusqu_au: d(2030, 10, 31),
        motif: "Chèque annoncé".into(),
    };
    ent.reporter_du_lot_for_actor(etab, u, r, &report)
        .await
        .unwrap();
    let apres = ent
        .apercu_prelevements_for_actor(etab, u, r, &date)
        .await
        .unwrap();
    assert!(apres.lignes.iter().all(|l| l.foyer_id != f));
    assert!(apres
        .ecartes
        .iter()
        .any(|x| x.foyer_id == f && x.motif.contains("Chèque annoncé")));
}

/// Retirer une famille alors que son prélèvement est déjà créé : refusé, pour ne jamais répondre « retiré » à tort.
#[tokio::test]
async fn retrait_refuse_une_fois_le_prelevement_cree() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille(&ent, &c).await;
    let e = eleve(&ent, etab, "Lou", d(2017, 3, 3), "externe").await;
    let f = foyer(&ent, etab, "Foyer déjà préparé").await;
    payeur_compte(&ent, etab, e, c.parent_lea.user_id, f, 100).await;
    exec(
        &ent,
        "UPDATE ent_fac_sepa_mandat SET statut = 'revoke' WHERE etablissement_id = $1",
        &[etab],
    )
    .await;
    ent.creer_mandat_sepa_for_actor(
        Role::Compta.as_str(),
        u,
        CreerMandatSepa {
            etablissement_id: etab,
            foyer_id: f,
            rum: format!("RUM-{}", &Uuid::new_v4().simple().to_string()[..10]),
            iban: "FR7630006000011234567890189".into(),
            bic: None,
            titulaire: "Parent".into(),
            signe_at: Utc::now(),
            actor_user_id: u,
        },
    )
    .await
    .unwrap();
    inscription_validee(&ent, etab, e).await;
    distributeur(&ent, etab).distribuer_tout().await.unwrap();
    let factures = brouillons(&ent, etab, f, "facture").await;
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures })
        .await
        .unwrap();
    ent.preparer_prelevements_for_actor(
        etab,
        u,
        r,
        &PreparationBody {
            date_execution: d(2030, 9, 30),
        },
    )
    .await
    .unwrap();
    let report = ReportLotBody {
        foyer_id: f,
        jusqu_au: d(2030, 9, 30),
        motif: "Chèque annoncé".into(),
    };
    assert!(matches!(
        ent.reporter_du_lot_for_actor(etab, u, r, &report).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let inconnu = ReportLotBody {
        foyer_id: Uuid::new_v4(),
        ..report
    };
    assert!(
        ent.reporter_du_lot_for_actor(etab, u, r, &inconnu)
            .await
            .is_err(),
        "foyer d'ailleurs"
    );
}

/// L'ancien prélèvement à la pièce ne se double pas quand deux demandes arrivent en même temps.
#[tokio::test]
async fn prelevement_a_la_piece_jamais_en_double() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let el = eleve(&ent, etab, "Nils", d(2016, 4, 4), "externe").await;
    let f = foyer(&ent, etab, "Foyer pièce").await;
    payeur_compte(&ent, etab, el, c.parent_lea.user_id, f, 100).await;
    let (facture, mandat) = (Uuid::new_v4(), Uuid::new_v4());
    exec(
        &ent,
        "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at)
         VALUES ($1, $2, $3, 'H-DOUBLE', 'Pièce historique', 'emise', 10000, now())",
        &[facture, etab, f],
    )
    .await;
    exec(
        &ent,
        "INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, titulaire, statut, signe_at)
         VALUES ($1, $2, $3, 'H-' || $1::text, 'FR7630006000011234567890189', 'Titulaire', 'actif', now())",
        &[mandat, etab, f],
    )
    .await;
    let demande = || {
        ent.planifier_prelevement_for_actor(
            r,
            domain_eleve::PlanifierPrelevement {
                etablissement_id: etab,
                facture_id: facture,
                mandat_id: mandat,
                montant_centimes: 10_000,
                date_execution: domain_eleve::horloge::jour_paris() + chrono::Days::new(40),
                actor_user_id: u,
            },
        )
    };
    let (a, b) = tokio::join!(demande(), demande());
    assert_eq!(
        a.is_ok() as u8 + b.is_ok() as u8,
        1,
        "{:?} / {:?}",
        a.err(),
        b.err()
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_fac_sepa_prelevement WHERE facture_id = $1",
            facture
        )
        .await,
        1
    );
}

/// Parents séparés sur un même compte : la facture ne donne pas à l'un l'adresse de l'autre.
#[test]
fn la_facture_ne_porte_qu_une_adresse_commune() {
    use crate::finances::adresse_commune;
    let a = Some("1 rue A\n14000 Caen");
    assert_eq!(adresse_commune([a]).as_deref(), Some("1 rue A 14000 Caen"));
    assert_eq!(
        adresse_commune([a, Some("1 RUE A  14000 Caen")]).as_deref(),
        Some("1 rue A 14000 Caen")
    );
    assert_eq!(adresse_commune([a, Some("2 rue B")]), None);
    // Adresse absente ou protégée chez l'un : rien n'est imprimé.
    assert_eq!(adresse_commune([a, None]), None);
    assert_eq!(adresse_commune([None, a]), None);
    assert_eq!(adresse_commune([]), None);
}

async fn facturer_annee(ent: &PgEnt, etab: Uuid, eleve: Uuid) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    crate::finances::facturer_annee_eleve(
        &mut tx,
        etab,
        ANNEE,
        eleve,
        None,
        None,
        Default::default(),
    )
    .await
    .unwrap()
    .unwrap();
    tx.commit().await.unwrap();
}

async fn desister_annee(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
    dossier: Uuid,
) -> crate::finances::ResultatInsertion {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    let res = crate::finances::facturer_desistement(
        &mut tx,
        etab,
        ANNEE,
        eleve,
        dossier,
        None,
        Default::default(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    res
}

/// Bascule d'année : la facture prend le régime du dossier validé de l'année facturée (EQ025) ;
/// un désistement retire les brouillons, puis propose un avoir une fois la facture émise (EQ027).
#[tokio::test]
async fn regime_du_dossier_et_desistement() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    grille(&ent, &c).await;
    let f = foyer(&ent, etab, "Foyer désistement").await;
    let e = eleve(&ent, etab, "Dora", d(2016, 6, 6), "externe").await;
    payeur_personne(&ent, etab, e, "Tonks", f, 100).await;
    sqlx::query(
        "INSERT INTO ent_eleve_scolarite_annee (id, etablissement_id, eleve_id, annee_scolaire, regime, statut)
         VALUES ($1,$2,$3,$4,'demi_pension','projetee')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(e)
    .bind(ANNEE)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let facturer = || facturer_annee(&ent, etab, e);
    facturer().await;
    let lignes = lignes_foyer(&ent, etab, f).await;
    assert!(
        lignes.iter().any(|l| l.1 == 300_000),
        "demi-pension du dossier : {lignes:?}"
    );

    let desister = |dossier: Uuid| desister_annee(&ent, etab, e, dossier);
    // Brouillon : retiré, aucun avoir.
    let res = desister(Uuid::new_v4()).await;
    assert_eq!(res.creees, 0);
    assert!(lignes_foyer(&ent, etab, f).await.is_empty());

    // Facture émise : avoir brouillon de toute l'année, une seule fois.
    facturer().await;
    let b = brouillons(&ent, etab, f, "facture").await;
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: b })
        .await
        .unwrap();
    let dossier = Uuid::new_v4();
    let res = desister(dossier).await;
    assert_eq!(res.montant, -(1_000_001 + 300_000));
    assert_eq!(brouillons(&ent, etab, f, "avoir").await.len(), 1);
    assert_eq!(desister(dossier).await.creees, 0);

    // La famille revient. Avoir encore en brouillon : supprimé, la facture émise vaut de nouveau.
    let retablir = || async {
        let mut tx = ent.pool_verif().begin().await.unwrap();
        crate::finances::retablir_apres_desistement(
            &mut tx,
            etab,
            ANNEE,
            e,
            None,
            Default::default(),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
    };
    retablir().await;
    assert!(brouillons(&ent, etab, f, "avoir").await.is_empty());
    assert!(brouillons(&ent, etab, f, "facture").await.is_empty());

    // Avoir déjà émis : ce qu'il a rendu est refacturé, une seule fois.
    assert_eq!(
        desister(Uuid::new_v4()).await.montant,
        -(1_000_001 + 300_000)
    );
    let a = brouillons(&ent, etab, f, "avoir").await;
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: a })
        .await
        .unwrap();
    retablir().await;
    retablir().await;
    let refacture: i64 = sqlx::query_scalar(
        "SELECT sum(l.quantite::bigint * l.montant_unitaire_centimes)::bigint FROM ent_fac_ligne l
           JOIN ent_fac_facture f ON f.id = l.facture_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND f.statut = 'brouillon' AND f.type_piece = 'facture'",
    )
    .bind(etab)
    .bind(e)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(refacture, 1_000_001 + 300_000);
    // Nouveau désistement avant l'émission : la refacturation en brouillon disparaît, sans avoir de plus.
    assert_eq!(desister(Uuid::new_v4()).await.creees, 0);
    assert!(brouillons(&ent, etab, f, "facture").await.is_empty());
}

/// Parents séparés (60 / 40) et départ de l'élève en cours d'année : chaque foyer garde un solde juste, vu pareil par
/// l'établissement et par la famille, avant et après le départ. Le foyer A règle en entier avant le départ : l'avoir
/// de sortie devient alors un crédit à lui rendre, jamais un solde négatif ; le foyer B n'a réglé que le tiers.
#[tokio::test]
async fn parents_separes_et_depart_en_cours_d_annee_gardent_des_soldes_justes() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (u, r) = compta(&c);
    let (du, dr) = direction(&c);
    grille(&ent, &c).await;
    let eleve = eleve(&ent, etab, "Camille", d(2017, 5, 5), "demi_pension").await;
    let (fa, fb) = (
        foyer(&ent, etab, "Foyer mère").await,
        foyer(&ent, etab, "Foyer père").await,
    );
    payeur_compte(&ent, etab, eleve, c.parent_lea.user_id, fa, 60).await;
    payeur_compte(&ent, etab, eleve, c.parent_tom.user_id, fb, 40).await;
    sqlx::query(
        "INSERT INTO ent_eleve_periode (id, etablissement_id, eleve_id, kind, valeur, date_debut)
         VALUES (gen_random_uuid(), $1, $2, 'regime', 'demi_pension', '2030-01-01')",
    )
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    inscription_validee(&ent, etab, eleve).await;
    let dist = distributeur(&ent, etab);
    dist.distribuer_tout().await.unwrap();
    let factures = [
        brouillons(&ent, etab, fa, "facture").await,
        brouillons(&ent, etab, fb, "facture").await,
    ]
    .concat();
    assert_eq!(factures.len(), 2, "une facture par foyer payeur");
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures })
        .await
        .unwrap();

    // Net dû d'un foyer : somme des pièces émises (les avoirs sont négatifs) ; réglé : règlements non annulés.
    async fn net(ent: &PgEnt, etab: Uuid, foyer: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(total_centimes), 0)::BIGINT FROM ent_fac_facture
              WHERE etablissement_id = $1 AND foyer_id = $2 AND statut <> 'brouillon'",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    }
    // Les deux vues (établissement, famille) disent la même chose et suivent net − réglé.
    async fn verifier(
        ent: &PgEnt,
        c: &LaboCast,
        foyer: Uuid,
        payeur: Uuid,
        regle: i64,
        etape: &str,
    ) {
        let (u, r) = compta(c);
        let etab = c.etablissement_id;
        let n = net(ent, etab, foyer).await;
        let a = ent.compte_foyer_for_actor(etab, u, r, foyer).await.unwrap();
        let f = ent
            .espace_finances_famille(etab, payeur)
            .await
            .unwrap()
            .comptes
            .into_iter()
            .find(|v| v.foyer_id == foyer)
            .unwrap_or_else(|| panic!("{etape} : le payeur ne voit pas son compte"));
        assert_eq!(
            (a.solde_centimes, a.credit_centimes),
            (f.solde_centimes, f.credit_centimes),
            "{etape} : vues différentes"
        );
        assert_eq!(
            a.solde_centimes,
            (n - regle).max(0),
            "{etape} : solde (net {n}, réglé {regle})"
        );
        assert_eq!(
            a.credit_centimes,
            (regle - n).max(0),
            "{etape} : crédit (net {n}, réglé {regle})"
        );
    }
    let payer = |foyer: Uuid, montant: i64| ent_types::paiements_reglement::EncaisserBody {
        foyer_id: foyer,
        moyen: "cheque".into(),
        montant_centimes: montant,
        recu_le: None,
        reference: None,
        payeur_libelle: None,
        imputations: None,
        cle_idempotence: Some(Uuid::new_v4().to_string()),
    };
    let (lea, tom) = (c.parent_lea.user_id, c.parent_tom.user_id);
    let (na, nb) = (net(&ent, etab, fa).await, net(&ent, etab, fb).await);
    assert!(na > 0 && nb > 0 && na > nb, "parts 60/40 : {na} et {nb}");
    verifier(&ent, &c, fa, lea, 0, "facturé, mère").await;
    verifier(&ent, &c, fb, tom, 0, "facturé, père").await;

    // La mère règle tout, le père un tiers.
    ent.encaisser_for_actor(etab, u, r, &payer(fa, na))
        .await
        .unwrap();
    ent.encaisser_for_actor(etab, u, r, &payer(fb, nb / 3))
        .await
        .unwrap();
    verifier(&ent, &c, fa, lea, na, "mère soldée").await;
    verifier(&ent, &c, fb, tom, nb / 3, "père un tiers").await;

    // Départ le 10 mars : un avoir en brouillon par foyer, émis par la comptabilité.
    ent.enregistrer_sortie_for_actor(
        etab,
        du,
        dr,
        eleve,
        &SortieBody {
            date_sortie: d(2031, 3, 10),
            motif: Some("déménagement".into()),
        },
    )
    .await
    .unwrap();
    dist.distribuer_tout().await.unwrap();
    let avoirs = [
        brouillons(&ent, etab, fa, "avoir").await,
        brouillons(&ent, etab, fb, "avoir").await,
    ]
    .concat();
    assert_eq!(avoirs.len(), 2, "un avoir de sortie par foyer");
    ent.emettre_for_actor(etab, u, r, &EmissionBody { factures: avoirs })
        .await
        .unwrap();
    let (na2, nb2) = (net(&ent, etab, fa).await, net(&ent, etab, fb).await);
    assert!(na2 < na && nb2 < nb, "le départ crédite les deux foyers");
    // Mère : tout était réglé, l'avoir devient un crédit ; père : le tiers réglé couvre ou non le nouveau net.
    verifier(&ent, &c, fa, lea, na, "mère après le départ").await;
    assert_eq!(
        ent.compte_foyer_for_actor(etab, u, r, fa)
            .await
            .unwrap()
            .credit_centimes,
        na - na2,
        "l'avoir de sortie est rendu à la mère"
    );
    verifier(&ent, &c, fb, tom, nb / 3, "père après le départ").await;
}

/// F9 (FAC-199) : un mois clos ne reçoit plus d'écriture ; la pièce est datée du jour. Réouverture par la direction.
#[tokio::test]
async fn f9_un_mois_clos_ne_recoit_plus_d_ecriture() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (dir, role_dir) = direction(&c);
    let (cpt, role_cpt) = compta(&c);
    let auj = crate::finances::aujourd_hui();
    let courant = chrono::Datelike::with_day(&auj, 1).unwrap();
    let precedent = courant.checked_sub_months(chrono::Months::new(1)).unwrap();

    assert!(matches!(
        ent.clore_periode_for_actor(etab, dir, role_dir, courant)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    ent.clore_periode_for_actor(etab, dir, role_dir, precedent)
        .await
        .unwrap();
    assert!(matches!(
        ent.clore_periode_for_actor(etab, dir, role_dir, precedent)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let p = ent
        .periodes_comptables_for_actor(etab, cpt, role_cpt)
        .await
        .unwrap();
    assert!(p
        .periodes
        .iter()
        .any(|x| x.mois == precedent && x.close && !x.cloturable));
    // Les mois d'avant la première clôture sont clos avec elle, sans pouvoir se rouvrir un par un.
    let avant = precedent
        .checked_sub_months(chrono::Months::new(2))
        .unwrap();
    assert!(p
        .periodes
        .iter()
        .any(|x| x.mois == avant && x.close && !x.cloturable && !x.reouvrable));
    let clos = |m: chrono::NaiveDate| {
        let ent = &ent;
        async move {
            sqlx::query_scalar::<_, bool>("SELECT ent_fin_mois_clos($1, $2)")
                .bind(etab)
                .bind(m.and_hms_opt(12, 0, 0).unwrap().and_utc())
                .fetch_one(ent.pool_verif())
                .await
                .unwrap()
        }
    };
    assert!(clos(avant).await && clos(precedent).await && !clos(courant).await);

    let f = foyer(&ent, etab, "Clôture").await;
    let facture = Uuid::new_v4();
    let dans_le_mois_clos = precedent.and_hms_opt(12, 0, 0).unwrap().and_utc();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at) VALUES ($1,$2,$3,$4,'Pièce tardive','emise',100, $5)")
        .bind(facture)
        .bind(etab)
        .bind(f)
        .bind(format!("T-{}", &facture.simple().to_string()[..10]))
        .bind(dans_le_mois_clos)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (emise,): (chrono::DateTime<Utc>,) =
        sqlx::query_as("SELECT emise_at FROM ent_fac_facture WHERE id = $1")
            .bind(facture)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(
        emise.date_naive() >= courant,
        "datée du jour, pas dans le mois clos"
    );

    // La compta ne rouvre pas ; la direction rouvre avec un motif.
    assert!(ent
        .rouvrir_periode_for_actor(etab, cpt, role_cpt, precedent, "erreur de saisie")
        .await
        .is_err());
    assert!(matches!(
        ent.rouvrir_periode_for_actor(etab, dir, role_dir, precedent, "x")
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    ent.rouvrir_periode_for_actor(etab, dir, role_dir, precedent, "erreur de saisie")
        .await
        .unwrap();
    assert!(!clos(precedent).await);
    let p = ent
        .periodes_comptables_for_actor(etab, dir, role_dir)
        .await
        .unwrap();
    assert!(p
        .periodes
        .iter()
        .any(|x| x.mois == precedent && x.rouverte && x.cloturable));
}
