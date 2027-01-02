//! Contrôle de la comptabilité (feature `labo`) : défauts relevés par l'audit.
//!
//! | Défaut | Test |
//! |---|---|
//! | validation concurrente d'une clôture de période (migration 6900) | `validation_attend_la_cloture_de_periode` |
//! | lettrage concurrent d'une clôture d'exercice | `lettrage_attend_la_cloture_d_exercice` |
//! | sceau : nombre d'écritures cohérent avec les têtes de plusieurs journaux | `sceau_de_plusieurs_journaux_conforme` |
//! | FEC : à-nouveaux en tête, à la date comptable | `fec_a_nouveaux_en_tete` |
//! | FEC : caractères de contrôle et guillemet initial | `fec_champs_texte_nettoyes` |
//! | bilan : provisions, emprunts, fonds dédiés, dépréciations | `bilan_classe_1_et_depreciations` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::comptabilite::*;
use uuid::Uuid;

fn d(y: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, j).unwrap()
}

struct Cg {
    etab: Uuid,
    sec: Uuid,
    compta: Uuid,
    exercice: Uuid,
    fin_compte: Uuid,
}

/// Base de test partagée : on ne vide que la comptabilité de l'établissement du test.
async fn vider(ent: &PgEnt, etab: Uuid) {
    let mut c = ent.pool_verif().acquire().await.unwrap();
    sqlx::query("SET session_replication_role = replica").execute(&mut *c).await.unwrap();
    for t in [
        "ent_cg_fonds_dedie", "ent_cg_subvention_reprise", "ent_cg_amortissement", "ent_cg_immobilisation", "ent_cg_subvention",
        "ent_cg_sceau_tete", "ent_cg_sceau", "ent_cg_etat_annuel_ligne", "ent_cg_etat_annuel", "ent_cg_fec",
        "ent_cg_lettrage_ligne", "ent_cg_lettrage", "ent_cg_balance_cabinet_justification", "ent_cg_balance_cabinet_ligne",
        "ent_cg_balance_cabinet", "ent_cg_revision_visa", "ent_cg_revision_compte",
        "ent_cg_rapprochement_bancaire", "ent_cg_mouvement_bancaire", "ent_cg_releve", "ent_cg_etat_rapprochement", "ent_cg_compte_bancaire",
        "ent_cg_caisse_comptage", "ent_cg_caisse_operation", "ent_cg_caisse", "ent_cg_prevision",
        "ent_cg_ecriture_ligne", "ent_cg_ecriture", "ent_cg_schema_ligne", "ent_cg_schema", "ent_cg_tiers", "ent_cg_compteur",
        "ent_cg_journal", "ent_cg_compte", "ent_cg_periode", "ent_cg_exercice", "ent_cg_geste", "ent_cg_entite",
    ] {
        sqlx::query(&format!("DELETE FROM {t} WHERE etablissement_id = $1")).bind(etab).execute(&mut *c).await.unwrap();
    }
    sqlx::query("SET session_replication_role = DEFAULT").execute(&mut *c).await.unwrap();
}

async fn fin_compte(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Uuid {
    let pool = ent.pool_verif();
    if let Some(id) = sqlx::query_scalar::<_, Uuid>("SELECT id FROM ent_fin_compte WHERE etablissement_id = $1 LIMIT 1")
        .bind(cast.etablissement_id)
        .fetch_optional(pool)
        .await
        .unwrap()
    {
        return id;
    }
    let entite: (Uuid,) = sqlx::query_as("SELECT ent_fin_entite_par_defaut($1)").bind(cast.etablissement_id).fetch_one(pool).await.unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fin_compte (id, etablissement_id, entite_facturation_id, type_debiteur, foyer_id, libelle_facturation, origine)
         VALUES ($1, $2, $3, 'foyer', $4, 'Foyer de test', 'manuel')",
    )
    .bind(id)
    .bind(cast.etablissement_id)
    .bind(entite.0)
    .bind(cast.foyer_lea_id)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn cadre(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Cg {
    vider(ent, cast.etablissement_id).await;
    let etab = cast.etablissement_id;
    let (sec, compta) = (cast.administratif.user_id, cast.compta.user_id);
    donner(ent, etab, sec, &["comptabilite.parametrer", "comptabilite.saisir", "comptabilite.valider"]).await;
    donner(ent, etab, compta, &["comptabilite.valider", "comptabilite.exporter"]).await;
    ent.cg_creer_entite_a(
        etab,
        sec,
        SEC,
        &CreerEntiteBody {
            raison_sociale: "OGEC de test".into(),
            siren: Some("123456789".into()),
            regime: None,
            seuil_double_validation_centimes: Some(5_000_000),
        },
        t(9, 9),
    )
    .await
    .unwrap();
    let ex = ent
        .cg_ouvrir_exercice_a(etab, sec, SEC, &OuvrirExerciceBody { du: d(2026, 9, 1), au: d(2027, 8, 31) }, t(9, 9))
        .await
        .unwrap();
    Cg { etab, sec, compta, exercice: ex.id, fin_compte: fin_compte(ent, cast).await }
}

async fn famille(ent: &PgEnt, c: &Cg) -> TiersDto {
    ent.cg_creer_tiers_a(
        c.etab,
        c.sec,
        SEC,
        &CreerTiersBody { type_tiers: "famille".into(), fin_compte_id: Some(c.fin_compte), compte_collectif_numero: None },
        t(9, 10),
    )
    .await
    .unwrap()
}

/// Facture de famille en brouillard.
async fn facture(ent: &PgEnt, c: &Cg, jour: NaiveDate, tiers_id: Uuid, montant: i64) -> Uuid {
    let fait = Uuid::new_v4();
    let f = FaitComptable {
        type_fait: "facture_famille".into(),
        fait_id: fait,
        version: 1,
        date_fait: jour,
        date_piece: None,
        piece_ref: Some(format!("FA-{}", &fait.simple().to_string()[..6])),
        libelle: "Contribution des familles".into(),
        journal_code: None,
        parallele: false,
        imputations: vec![
            ImputationFait { role: "ttc".into(), montant_centimes: montant, compte_numero: None, tiers_id: Some(tiers_id) },
            ImputationFait { role: "produit".into(), montant_centimes: montant, compte_numero: Some("706100".into()), tiers_id: None },
        ],
    };
    ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await.unwrap().id
}

async fn valider(ent: &PgEnt, c: &Cg, id: Uuid) {
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![id] }, t(9, 14)).await.unwrap();
}

async fn clore_periodes(ent: &PgEnt, c: &Cg) {
    let ex = ent.cg_exercices_a(c.etab, c.compta, COMPTA).await.unwrap().into_iter().find(|e| e.id == c.exercice).unwrap();
    for p in &ex.periodes {
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p.id, t(9, 17)).await.unwrap();
    }
}

#[tokio::test]
async fn validation_attend_la_cloture_de_periode() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre(&ent, &cast).await;
    let fam = famille(&ent, &c).await;
    let id = facture(&ent, &c, d(2026, 9, 5), fam.id, 1_000).await;
    // Clôture en cours, non validée : la validation ne la voit pas encore.
    let mut cloture = ent.pool_verif().begin().await.unwrap();
    sqlx::query(
        "UPDATE ent_cg_periode SET etat = 'close', close_le = now(), close_par_user_id = $3 \
          WHERE etablissement_id = $1 AND exercice_id = $2 AND debut = DATE '2026-09-01'",
    )
    .bind(c.etab)
    .bind(c.exercice)
    .bind(c.sec)
    .execute(&mut *cloture)
    .await
    .unwrap();
    let corps = ValiderBody { ecriture_ids: vec![id] };
    let (r, ()) = tokio::join!(ent.cg_valider_a(c.etab, c.compta, COMPTA, &corps, t(9, 14)), async {
        sqlx::query("SELECT pg_sleep(1)").execute(&mut *cloture).await.unwrap();
        cloture.commit().await.unwrap();
    });
    assert!(r.is_err(), "validée dans une période close : {r:?}");
    assert_eq!(ent.cg_ecriture_a(c.etab, c.compta, COMPTA, id).await.unwrap().etat, "brouillard");
}

#[tokio::test]
async fn lettrage_attend_la_cloture_d_exercice() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre(&ent, &cast).await;
    let fam = famille(&ent, &c).await;
    let id = facture(&ent, &c, d(2026, 10, 5), fam.id, 1_000).await;
    valider(&ent, &c, id).await;
    ent.cg_contrepasser_a(c.etab, c.compta, COMPTA, id, &ContrepasserBody { motif: "Erreur de tarif".into(), date: None }, t(9, 15))
        .await
        .unwrap();
    let ids: Vec<Uuid> = ent
        .cg_lignes_lettrables_a(c.etab, c.compta, COMPTA, "411000", None, "non_lettrees")
        .await
        .unwrap()
        .iter()
        .map(|l| l.ligne_id)
        .collect();
    assert_eq!(ids.len(), 2);
    clore_periodes(&ent, &c).await;
    let mut cloture = ent.pool_verif().begin().await.unwrap();
    sqlx::query("UPDATE ent_cg_exercice SET etat = 'clos', clos_le = now(), clos_par_user_id = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(c.exercice)
        .bind(c.sec)
        .execute(&mut *cloture)
        .await
        .unwrap();
    let corps = LettrerBody { ligne_ids: ids };
    let (r, ()) = tokio::join!(ent.cg_lettrer_a(c.etab, c.sec, SEC, &corps, t(9, 18)), async {
        sqlx::query("SELECT pg_sleep(1)").execute(&mut *cloture).await.unwrap();
        cloture.commit().await.unwrap();
    });
    en_conflit(r);
}

#[tokio::test]
async fn sceau_de_plusieurs_journaux_conforme() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre(&ent, &cast).await;
    let fam = famille(&ent, &c).await;
    for jour in [5, 6] {
        let id = facture(&ent, &c, d(2026, 10, jour), fam.id, 1_000).await;
        valider(&ent, &c, id).await;
    }
    let l = |n: &str, dd, cc| LigneOdBody {
        compte_numero: n.into(),
        section_activite_id: None,
        tiers_id: None,
        libelle: None,
        debit_centimes: dd,
        credit_centimes: cc,
        echeance: None,
    };
    let od = ent
        .cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &SaisirOdBody {
                journal_code: None,
                date_ecriture: d(2026, 10, 7),
                date_piece: None,
                piece_ref: Some("F-1".into()),
                libelle: "Énergie".into(),
                lignes: vec![l("606100", 500, 0), l("512000", 0, 500)],
            },
            t(9, 13),
        )
        .await
        .unwrap();
    valider(&ent, &c, od.id).await;
    let s = ent.cg_sceller_a(c.etab, c.sec, SEC, c.exercice, t(9, 15)).await.unwrap();
    assert_eq!((s.nb_ecritures, s.nb_journaux), (3, 2));
    let ctl = ent.cg_controler_sceaux_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16)).await.unwrap();
    assert!(ctl[0].conforme, "{:?}", ctl[0].anomalies);
}

#[tokio::test]
async fn fec_a_nouveaux_en_tete() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre(&ent, &cast).await;
    let fam = famille(&ent, &c).await;
    let id = facture(&ent, &c, d(2026, 10, 5), fam.id, 9_000).await;
    valider(&ent, &c, id).await;
    let suivant = ent
        .cg_ouvrir_exercice_a(c.etab, c.sec, SEC, &OuvrirExerciceBody { du: d(2027, 9, 1), au: d(2028, 8, 31) }, t(9, 15))
        .await
        .unwrap();
    // Validée avant la clôture : sa date de validation précède celle des à-nouveaux.
    let tot = facture(&ent, &c, d(2027, 11, 5), fam.id, 500).await;
    valider(&ent, &c, tot).await;
    // Les factures semées sont comptabilisées et validées : la clôture l'exige (CGA-227).
    let periode = ent_types::comptabilite::ComptabiliserFinancesBody { du: d(2026, 9, 1), au: d(2027, 8, 31) };
    let r = ent.cg_comptabiliser_finances_a(c.etab, c.sec, SEC, &periode, t(9, 15)).await.unwrap();
    assert!(r.refuses.is_empty(), "{:?}", r.refuses);
    let brouillards: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_cg_ecriture WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'brouillard'",
    )
    .bind(c.etab)
    .bind(c.exercice)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    for id in brouillards {
        valider(&ent, &c, id).await;
    }
    clore_periodes(&ent, &c).await;
    let ex = ent.cg_exercices_a(c.etab, c.compta, COMPTA).await.unwrap().into_iter().find(|e| e.id == suivant.id).unwrap();
    ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, ex.periodes[0].id, t(9, 17)).await.unwrap();
    ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(10, 18)).await.unwrap();
    let fec = ent.cg_fec_a(c.etab, c.compta, COMPTA, suivant.id, t(10, 19)).await.unwrap();
    let premiere: Vec<&str> = fec.contenu.lines().nth(1).unwrap().split('\t').collect();
    assert_eq!((premiere[0], premiere[3]), ("AN", "20270901"), "{}", fec.contenu);
    assert_eq!(fec.controles, Vec::<String>::new(), "{}", fec.contenu);
}

/// Balance reprise en N+1 puis clôture de N : refusée, sinon l'ouverture compterait deux fois.
#[tokio::test]
async fn cloture_refusee_si_balance_reprise_dans_l_exercice_suivant() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre(&ent, &cast).await;
    let suivant = ent
        .cg_ouvrir_exercice_a(c.etab, c.sec, SEC, &OuvrirExerciceBody { du: d(2027, 9, 1), au: d(2028, 8, 31) }, t(9, 15))
        .await
        .unwrap();
    let l = |numero: &str, debit, credit| LigneRepriseBody {
        compte_numero: numero.into(),
        tiers_numero: None,
        debit_centimes: debit,
        credit_centimes: credit,
    };
    let corps = ReprendreBalanceBody {
        reference: "Balance 2027".into(),
        total_debit_centimes: 1_000,
        total_credit_centimes: 1_000,
        lignes: vec![l("512000", 1_000, 0), l("101000", 0, 1_000)],
    };
    ent.cg_reprendre_balance_a(c.etab, c.sec, SEC, suivant.id, &corps, t(9, 16)).await.unwrap();
    let pre = ent.cg_preparer_cloture_a(c.etab, c.compta, COMPTA, c.exercice).await.unwrap();
    assert!(pre.controles.iter().any(|x| x.code == "reprise_absente" && !x.ok), "{:?}", pre.controles);
}

#[test]
fn fec_champs_texte_nettoyes() {
    let l = crate::comptabilite_fec::LigneBrute {
        journal_code: "VT".into(),
        journal_libelle: "Ventes".into(),
        numero: 1,
        date_ecriture: d(2026, 9, 10),
        compte_numero: "411000".into(),
        compte_libelle: "\"Familles".into(),
        tiers_numero: None,
        tiers_type: None,
        piece_ref: Some("P1".into()),
        date_piece: None,
        libelle: " \" a\u{0}b\u{b}c\u{85}d".into(),
        debit_centimes: 100,
        credit_centimes: 0,
        lettrage_code: None,
        date_lettrage: None,
        date_validation: d(2026, 9, 30),
    };
    let ligne = crate::comptabilite_fec::ligne_fec(&l);
    let champs: Vec<&str> = ligne.split('\t').collect();
    assert_eq!((champs[5], champs[10]), ("Familles", "a b c d"));
}

#[test]
fn bilan_classe_1_et_depreciations() {
    let soldes: Vec<(String, i64)> = [
        ("101000", -10_000),
        ("151000", -1_000),
        ("164000", -2_000),
        ("194000", -3_000),
        ("411000", 8_000),
        ("491000", -500),
        ("512000", 9_000),
        ("590000", -200),
        ("706100", -300),
    ]
    .iter()
    .map(|(n, v)| (n.to_string(), *v))
    .collect();
    let (p, actif, passif, _) = crate::comptabilite_etats::calculer(&soldes);
    assert_eq!((actif, passif), (16_300, 16_300));
    let m = |c: &str| p.iter().find(|x| x.1 == c).map(|x| x.3);
    assert_eq!(m("fonds_propres"), Some(10_000));
    assert_eq!((m("provisions"), m("emprunts"), m("fonds_dedies")), (Some(1_000), Some(2_000), Some(3_000)));
    assert_eq!((m("creances"), m("disponibilites"), m("dettes")), (Some(7_500), Some(8_800), Some(0)));
}

/// PAY-179 — un rapprochement daté d'une période comptable close ne se défait plus, et le refus le dit.
#[tokio::test]
async fn rapprochement_d_une_periode_close_ne_se_defait_pas() {
    use ent_types::paiements_banque::{AffecterBody, ImporterReleveBody};
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre(&ent, &cast).await;
    let seq = format!("{}", Uuid::new_v4().as_u128() % 90_000_000 + 1000);
    let contenu = crate::tests_paiements_p5::camt(&seq, "NOTPROVIDED", 4_100, 4_200, "F9999-000002", 1_300).replace("2026-03", "2026-09").replace("09-31", "09-30");
    let imp = ent
        .importer_releve_for_actor(c.etab, c.compta, COMPTA, &ImporterReleveBody { format: "camt".into(), contenu, profil_id: None, compte_confirme: true })
        .await
        .unwrap();
    let ligne = ent.lignes_releve_for_actor(c.etab, c.compta, COMPTA, imp.releves[0].id, None).await.unwrap()[0].id;
    let corps = AffecterBody { cible: "autre".into(), objet_id: None, motif: Some("virement de la mairie".into()) };
    let lien = ent.affecter_ligne_for_actor(c.etab, c.compta, COMPTA, ligne, &corps).await.unwrap();
    sqlx::query("UPDATE ent_cg_periode SET etat = 'close', close_le = now(), close_par_user_id = $3 WHERE etablissement_id = $1 AND exercice_id = $2 AND debut = DATE '2026-09-01'")
        .bind(c.etab)
        .bind(c.exercice)
        .bind(c.sec)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r = ent.annuler_rapprochement_for_actor(c.etab, c.compta, COMPTA, lien.id, "erreur de saisie").await;
    assert!(format!("{r:?}").contains("close"), "{r:?}");
}

/// PAY-215 / socle 48 — une perte sur créance passe en écriture (654 contre la famille), une seule fois.
#[tokio::test]
async fn une_perte_sur_creance_passe_en_compte_654() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre(&ent, &cast).await;
    let facture = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, compte_id, numero, libelle, statut, total_centimes, emise_at)
         VALUES ($1, $2, $3, $4, $5, 'Scolarité', 'emise', 12000, TIMESTAMPTZ '2026-09-10 10:00Z')",
    )
    .bind(facture)
    .bind(c.etab)
    .bind(cast.foyer_lea_id)
    .bind(c.fin_compte)
    .bind(format!("PERTE-{}", &facture.simple().to_string()[..8]))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_pay_creance_perte (id, etablissement_id, facture_id, montant_centimes, motif, decide_par, decide_le)
         VALUES ($1, $2, $3, 7000, 'Effacement', $4, TIMESTAMPTZ '2026-10-15 10:00Z')",
    )
    .bind(Uuid::new_v4())
    .bind(c.etab)
    .bind(facture)
    .bind(c.sec)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let periode = ent_types::comptabilite::ComptabiliserFinancesBody { du: d(2026, 10, 1), au: d(2026, 10, 31) };
    let r = ent.cg_comptabiliser_finances_a(c.etab, c.sec, SEC, &periode, t(9, 15)).await.unwrap();
    assert_eq!(r.pertes, 1, "{:?}", r.refuses);
    let (debit,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(l.debit_centimes), 0)::BIGINT FROM ent_cg_ecriture_ligne l
           JOIN ent_cg_compte k ON k.id = l.compte_id AND k.etablissement_id = l.etablissement_id
          WHERE l.etablissement_id = $1 AND k.numero = '654000'",
    )
    .bind(c.etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(debit, 7_000);
    let encore = ent.cg_comptabiliser_finances_a(c.etab, c.sec, SEC, &periode, t(9, 16)).await.unwrap();
    assert_eq!(encore.pertes, 0);
}
