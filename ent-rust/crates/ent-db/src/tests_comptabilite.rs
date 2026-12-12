//! Socle 48 (comptabilité), lot CG1 : le moteur d'écritures (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | droits `comptabilite.*`, entité unique, plan et schémas livrés, exercices contigus, sous-comptes (D-048), tiers sans nom | `parametrage_droits_exercices_plan_tiers` |
//! | R-CG1 idempotence, rôles et équilibre du fait, R-CG9 recalcul du brouillard seulement, R-CG8 report en période ouverte | `comptabiliser_idempotent_equilibre_recalcul` |
//! | R-CG10 numéro continu, empreinte chaînée, immuabilité en base (UPDATE/DELETE/INSERT refusés), validation tout ou rien | `validation_numerotation_chainage_immuabilite` |
//! | R-CG12, R-CG13, R-CG23 saisie manuelle : famille, pièce, équilibre, auteur ≠ valideur | `saisie_manuelle_regles` |
//! | R-CG11 contrepassation unique et liée ; balance équilibrée | `contrepassation_et_balance` |
//! | R-CG8 clôture de période dans l'ordre, sans brouillard, définitive | `cloture_de_periode` |
//! | §9.3 contrôle d'intégrité : trou, empreinte, déséquilibre détectés | `integrite_detecte_les_alterations` |
//! | schémas figés, journal des gestes en ajout seul | `schemas_figes_et_gestes_en_ajout_seul` |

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

async fn vider(ent: &PgEnt) {
    let mut c = ent.pool_verif().acquire().await.unwrap();
    sqlx::query("SET session_replication_role = replica").execute(&mut *c).await.unwrap();
    for t in [
        "ent_cg_sceau_tete", "ent_cg_sceau", "ent_cg_etat_annuel_ligne", "ent_cg_etat_annuel", "ent_cg_fec", "ent_cg_ecriture_ligne", "ent_cg_ecriture", "ent_cg_schema_ligne", "ent_cg_schema", "ent_cg_tiers", "ent_cg_compteur",
        "ent_cg_journal", "ent_cg_compte", "ent_cg_periode", "ent_cg_exercice", "ent_cg_geste", "ent_cg_entite",
    ] {
        sqlx::query(&format!("DELETE FROM {t}")).execute(&mut *c).await.unwrap();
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

/// Entité, exercice 2026-09-01 → 2027-08-31 ; le secrétariat paramètre, saisit et valide ; la comptabilité valide et lit.
async fn cadre_cg(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Cg {
    vider(ent).await;
    let etab = cast.etablissement_id;
    let (sec, compta) = (cast.administratif.user_id, cast.compta.user_id);
    donner(ent, etab, sec, &["comptabilite.parametrer", "comptabilite.saisir", "comptabilite.valider"]).await;
    donner(ent, etab, compta, &["comptabilite.valider"]).await;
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

async fn tiers(ent: &PgEnt, c: &Cg, type_: &str, fin: Option<Uuid>) -> TiersDto {
    ent.cg_creer_tiers_a(
        c.etab,
        c.sec,
        SEC,
        &CreerTiersBody { type_tiers: type_.into(), fin_compte_id: fin, compte_collectif_numero: None },
        t(9, 10),
    )
    .await
    .unwrap()
}

fn facture(fait: Uuid, jour: NaiveDate, tiers_id: Uuid, ttc: i64, reduction: i64) -> FaitComptable {
    let mut imputations = vec![
        ImputationFait { role: "ttc".into(), montant_centimes: ttc, compte_numero: None, tiers_id: Some(tiers_id) },
        ImputationFait { role: "produit".into(), montant_centimes: ttc + reduction, compte_numero: Some("706100".into()), tiers_id: None },
    ];
    if reduction > 0 {
        imputations.push(ImputationFait { role: "reduction".into(), montant_centimes: reduction, compte_numero: None, tiers_id: None });
    }
    FaitComptable {
        type_fait: "facture_famille".into(),
        fait_id: fait,
        version: 1,
        date_fait: jour,
        date_piece: None,
        piece_ref: Some(format!("FA-{}", &fait.simple().to_string()[..6])),
        libelle: "Contribution des familles".into(),
        journal_code: None,
        parallele: false,
        imputations,
    }
}

async fn sql_echoue(ent: &PgEnt, sql: &str) -> String {
    sqlx::query(sql).execute(ent.pool_verif()).await.expect_err(sql).to_string()
}

#[tokio::test]
async fn parametrage_droits_exercices_plan_tiers() {
    let Some((ent, cast)) = labo().await else { return };
    vider(&ent).await;
    let etab = cast.etablissement_id;
    let (sec, compta) = (cast.administratif.user_id, cast.compta.user_id);
    let corps = CreerEntiteBody { raison_sociale: "OGEC".into(), siren: None, regime: None, seuil_double_validation_centimes: None };
    // Aucun droit par défaut (D-017).
    assert!(matches!(ent.cg_creer_entite_a(etab, sec, SEC, &corps, t(9, 9)).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.cg_entite_a(etab, compta, COMPTA).await, Err(EntDbError::Forbidden)));
    donner(&ent, etab, sec, &["comptabilite.parametrer"]).await;
    invalide(ent.cg_creer_entite_a(etab, sec, SEC, &CreerEntiteBody { raison_sociale: " ".into(), ..corps.clone() }, t(9, 9)).await);
    invalide(ent.cg_creer_entite_a(etab, sec, SEC, &CreerEntiteBody { siren: Some("12".into()), ..corps.clone() }, t(9, 9)).await);
    invalide(ent.cg_creer_entite_a(etab, sec, SEC, &CreerEntiteBody { regime: Some("x".into()), ..corps.clone() }, t(9, 9)).await);
    let e = ent.cg_creer_entite_a(etab, sec, SEC, &corps, t(9, 9)).await.unwrap();
    assert_eq!(e.nb_journaux, 7);
    assert_eq!(e.nb_comptes as usize, crate::comptabilite_plan::PLAN_ANC.len());
    assert_eq!(e.nb_schemas as usize, crate::comptabilite_plan::SCHEMAS.len());
    assert_eq!(e.tva_regime, "non_recuperable");
    en_conflit(ent.cg_creer_entite_a(etab, sec, SEC, &corps, t(9, 9)).await);
    // Lecture : `comptabilite.lire` ; l'inclusion par `parametrer` ouvre la lecture.
    assert_eq!(ent.cg_entite_a(etab, sec, SEC).await.unwrap().id, e.id);

    // Exercices : durée, contiguïté, chevauchement.
    let ouvrir = |du, au| {
        let ent = &ent;
        async move { ent.cg_ouvrir_exercice_a(etab, sec, SEC, &OuvrirExerciceBody { du, au }, t(9, 9)).await }
    };
    invalide(ouvrir(d(2026, 9, 1), d(2026, 9, 1)).await);
    invalide(ouvrir(d(2026, 9, 1), d(2028, 6, 1)).await);
    let ex = ouvrir(d(2026, 9, 1), d(2027, 8, 31)).await.unwrap();
    assert_eq!(ex.periodes.len(), 12);
    assert_eq!(ex.periodes[0].fin, d(2026, 9, 30));
    assert_eq!(ex.periodes[5].fin, d(2027, 2, 28));
    en_conflit(ouvrir(d(2027, 9, 2), d(2028, 8, 31)).await);
    en_conflit(ouvrir(d(2027, 3, 1), d(2028, 2, 29)).await);
    assert_eq!(ouvrir(d(2027, 9, 1), d(2028, 8, 31)).await.unwrap().periodes.len(), 12);
    assert_eq!(ent.cg_exercices_a(etab, sec, SEC).await.unwrap().len(), 2);

    // Sous-comptes : prolongent un compte du plan ; héritent la nature.
    let ajout = |n: &str| {
        let ent = &ent;
        let corps = AjouterCompteBody { numero: n.into(), libelle: "Contribution — option".into() };
        async move { ent.cg_ajouter_compte_a(etab, sec, SEC, &corps, t(9, 11)).await }
    };
    let c = ajout("706150").await.unwrap();
    assert_eq!(c.parent_numero.as_deref(), Some("706100"));
    assert_eq!(c.nature, "general");
    let col = ajout("4110012").await.unwrap();
    assert_eq!((col.parent_numero.as_deref(), col.nature.as_str()), (Some("411000"), "tiers_collectif"));
    en_conflit(ajout("706150").await);
    invalide(ajout("12").await);
    invalide(ajout("0706150").await);
    invalide(ajout("8999999").await);
    en_conflit(ent.cg_activer_compte_a(etab, sec, SEC, "512000", false, t(9, 11)).await);
    ent.cg_activer_compte_a(etab, sec, SEC, "706150", false, t(9, 11)).await.unwrap();
    assert!(!ent.cg_plan_a(etab, sec, SEC).await.unwrap().iter().find(|c| c.numero == "706150").unwrap().actif);
    invalide(ent.cg_activer_compte_a(etab, sec, SEC, "999999", true, t(9, 11)).await);

    // Tiers : numéros lisibles, jamais de nom ; une famille reprend le compte payeur.
    let fin = fin_compte(&ent, &cast).await;
    let f1 = ent
        .cg_creer_tiers_a(etab, sec, SEC, &CreerTiersBody { type_tiers: "fournisseur".into(), fin_compte_id: None, compte_collectif_numero: None }, t(9, 12))
        .await
        .unwrap();
    let f2 = ent
        .cg_creer_tiers_a(etab, sec, SEC, &CreerTiersBody { type_tiers: "fournisseur".into(), fin_compte_id: None, compte_collectif_numero: None }, t(9, 12))
        .await
        .unwrap();
    assert_eq!((f1.numero.as_str(), f2.numero.as_str()), ("F000001", "F000002"));
    assert_eq!(f1.compte_collectif_numero, "401000");
    let fam = tiers(&ent, &Cg { etab, sec, compta, exercice: ex.id, fin_compte: fin }, "famille", Some(fin)).await;
    assert!(fam.numero.starts_with('C') && fam.numero.len() == 7);
    en_conflit(
        ent.cg_creer_tiers_a(etab, sec, SEC, &CreerTiersBody { type_tiers: "famille".into(), fin_compte_id: Some(fin), compte_collectif_numero: None }, t(9, 12)).await,
    );
    invalide(ent.cg_creer_tiers_a(etab, sec, SEC, &CreerTiersBody { type_tiers: "famille".into(), fin_compte_id: None, compte_collectif_numero: None }, t(9, 12)).await);
    invalide(ent.cg_creer_tiers_a(etab, sec, SEC, &CreerTiersBody { type_tiers: "fournisseur".into(), fin_compte_id: Some(fin), compte_collectif_numero: None }, t(9, 12)).await);
    invalide(ent.cg_creer_tiers_a(etab, sec, SEC, &CreerTiersBody { type_tiers: "fournisseur".into(), fin_compte_id: None, compte_collectif_numero: Some("512000".into()) }, t(9, 12)).await);
    invalide(ent.cg_creer_tiers_a(etab, sec, SEC, &CreerTiersBody { type_tiers: "robot".into(), fin_compte_id: None, compte_collectif_numero: None }, t(9, 12)).await);
}

#[tokio::test]
async fn comptabiliser_idempotent_equilibre_recalcul() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let fait = Uuid::new_v4();
    let e1 = ent.cg_comptabiliser(c.etab, c.sec, &facture(fait, d(2026, 10, 5), fam.id, 9_000, 1_000), false, t(9, 13)).await.unwrap();
    assert_eq!((e1.etat.as_str(), e1.journal_code.as_str(), e1.total_centimes), ("brouillard", "VT", 10_000));
    assert_eq!(e1.lignes.len(), 3);
    assert!(e1.lignes.iter().any(|l| l.compte_numero == "411000" && l.tiers_numero.as_deref() == Some(fam.numero.as_str()) && l.debit_centimes == 9_000));
    assert!(e1.lignes.iter().any(|l| l.compte_numero == "709000" && l.debit_centimes == 1_000));
    assert!(e1.lignes.iter().any(|l| l.compte_numero == "706100" && l.credit_centimes == 10_000));
    // R-CG1 : idempotent (le second appel, même avec d'autres montants, ne change rien).
    let e2 = ent.cg_comptabiliser(c.etab, c.sec, &facture(fait, d(2026, 10, 5), fam.id, 5_000, 0), false, t(9, 14)).await.unwrap();
    assert_eq!(e2, e1);
    // R-CG9 : le brouillard se recalcule (même clé), il garde son identité.
    let e3 = ent.cg_comptabiliser(c.etab, c.sec, &facture(fait, d(2026, 10, 5), fam.id, 5_000, 0), true, t(9, 15)).await.unwrap();
    assert_eq!((e3.id, e3.total_centimes, e3.lignes.len()), (e1.id, 5_000, 2));
    // Refus : déséquilibre, rôle inconnu, montant nul, type inconnu, date hors exercice, compte collectif ou inconnu, tiers manquant.
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 1_000);
    f.imputations[1].montant_centimes += 1;
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations.push(ImputationFait { role: "inconnu".into(), montant_centimes: 1, compte_numero: None, tiers_id: None });
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations[0].montant_centimes = 0;
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.type_fait = "inconnu_xyz".into();
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2030, 1, 1), fam.id, 9_000, 0), false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations[1].compte_numero = Some("411000".into());
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations[1].compte_numero = Some("123456".into());
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations[0].tiers_id = None;
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    // Après validation, plus de recalcul (R-CG9) : contrepasser.
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![e1.id] }, t(9, 16)).await.unwrap();
    en_conflit(ent.cg_comptabiliser(c.etab, c.sec, &facture(fait, d(2026, 10, 5), fam.id, 7_000, 0), true, t(9, 17)).await);
    // Une écriture automatique n'est jamais saisie à la main : la table le refuse.
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_ecriture SET saisie_manuelle = true WHERE id = '{}'", e1.id)).await;
    assert!(m.contains("immuable"), "{m}");
}

#[tokio::test]
async fn validation_numerotation_chainage_immuabilite() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let mut ids = Vec::new();
    for i in 0..3 {
        ids.push(ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5 + i), fam.id, 1_000 * (i as i64 + 1), 0), false, t(9, 13)).await.unwrap().id);
    }
    // Tout ou rien : un identifiant inconnu fait échouer l'ensemble, rien n'est numéroté.
    assert!(ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![ids[0], Uuid::new_v4()] }, t(9, 16)).await.is_err());
    assert_eq!(ent.cg_ecriture_a(c.etab, c.compta, COMPTA, ids[0]).await.unwrap().etat, "brouillard");
    // Sans le droit de valider : refusé.
    assert!(matches!(ent.cg_valider_a(c.etab, cast.prof.user_id, "prof", &ValiderBody { ecriture_ids: ids.clone() }, t(9, 16)).await, Err(EntDbError::Forbidden)));
    let v = ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: ids.clone() }, t(9, 16)).await.unwrap();
    let nums: Vec<i64> = v.iter().map(|e| e.numero.unwrap()).collect();
    assert_eq!(nums, vec![1, 2, 3], "numéros continus, dans l'ordre des dates");
    assert!(v.iter().all(|e| e.etat == "validee" && e.empreinte.as_ref().is_some_and(|x| x.len() == 64) && e.valide_le.is_some()));
    let (e0, e1) = (v[0].empreinte.clone().unwrap(), v[1].empreinte.clone().unwrap());
    assert_ne!(e0, e1);
    en_conflit(ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![ids[0]] }, t(9, 17)).await);
    // La suivante prend le numéro 4, chaînée à la 3.
    let n4 = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 9), fam.id, 500, 0), false, t(9, 13)).await.unwrap();
    let v4 = ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![n4.id] }, t(9, 18)).await.unwrap();
    assert_eq!(v4[0].numero, Some(4));
    let prec: Option<String> = sqlx::query_scalar("SELECT empreinte_precedente FROM ent_cg_ecriture WHERE id = $1").bind(n4.id).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(prec, v[2].empreinte);
    // Immuabilité en base (R-CG10).
    for sql in [
        format!("UPDATE ent_cg_ecriture SET libelle = 'x' WHERE id = '{}'", ids[0]),
        format!("DELETE FROM ent_cg_ecriture WHERE id = '{}'", ids[0]),
        format!("UPDATE ent_cg_ecriture SET numero = 99 WHERE id = '{}'", ids[0]),
        format!("UPDATE ent_cg_ecriture_ligne SET debit_centimes = debit_centimes + 1 WHERE ecriture_id = '{}' AND debit_centimes > 0", ids[0]),
        format!("DELETE FROM ent_cg_ecriture_ligne WHERE ecriture_id = '{}'", ids[0]),
    ] {
        let m = sql_echoue(&ent, &sql).await;
        assert!(m.contains("immuable") || m.contains("interdite"), "{sql} : {m}");
    }
    let m = sql_echoue(
        &ent,
        &format!(
            "INSERT INTO ent_cg_ecriture_ligne (id, etablissement_id, ecriture_id, ordre, compte_id, debit_centimes) \
             SELECT gen_random_uuid(), etablissement_id, ecriture_id, 99, compte_id, 1 FROM ent_cg_ecriture_ligne WHERE ecriture_id = '{}' LIMIT 1",
            ids[0]
        ),
    )
    .await;
    assert!(m.contains("aucune ligne"), "{m}");
    // Le lettrage reste possible sur une écriture validée (CG9) : seul changement admis.
    sqlx::query("UPDATE ent_cg_ecriture_ligne SET lettrage_code = 'AA', lettre_le = now() WHERE ecriture_id = $1 AND debit_centimes > 0")
        .bind(ids[0])
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // L'équilibre est aussi contrôlé en base : un brouillard déséquilibré ne se valide pas.
    let brouillon = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 10), fam.id, 700, 0), false, t(9, 13)).await.unwrap();
    sqlx::query("UPDATE ent_cg_ecriture_ligne SET debit_centimes = 8 WHERE ecriture_id = $1 AND debit_centimes > 0").bind(brouillon.id).execute(ent.pool_verif()).await.unwrap();
    invalide(ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![brouillon.id] }, t(9, 19)).await);
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_ecriture SET etat = 'validee', numero = 50, valide_le = now(), valide_par_user_id = '{}', empreinte = repeat('a', 64) WHERE id = '{}'", c.compta, brouillon.id)).await;
    assert!(m.contains("déséquilibrée"), "{m}");
    // Une écriture sans pièce ne se valide pas (R-CG13) : la base le refuse aussi.
    let sans_piece = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 11), fam.id, 300, 0), false, t(9, 13)).await.unwrap();
    sqlx::query("UPDATE ent_cg_ecriture SET piece_ref = NULL WHERE id = $1").bind(sans_piece.id).execute(ent.pool_verif()).await.unwrap();
    invalide(ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![sans_piece.id] }, t(9, 19)).await);
}

#[tokio::test]
async fn saisie_manuelle_regles() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let ligne = |compte: &str, debit, credit| LigneOdBody { compte_numero: compte.into(), section_activite_id: None, tiers_id: None, libelle: None, debit_centimes: debit, credit_centimes: credit, echeance: None };
    let od = |lignes: Vec<LigneOdBody>, piece: Option<&str>, journal: Option<&str>, jour| SaisirOdBody {
        journal_code: journal.map(Into::into),
        date_ecriture: jour,
        date_piece: None,
        piece_ref: piece.map(Into::into),
        libelle: "Régularisation".into(),
        lignes,
    };
    let jour = d(2026, 11, 20);
    let saisir = |b: SaisirOdBody| {
        let ent = &ent;
        let (etab, sec) = (c.etab, c.sec);
        async move { ent.cg_saisir_od_a(etab, sec, SEC, &b, t(9, 13)).await }
    };
    // Droit `comptabilite.saisir` exigé.
    let b = od(vec![ligne("627000", 100, 0), ligne("512000", 0, 100)], Some("RIB-1"), None, jour);
    assert!(matches!(ent.cg_saisir_od_a(c.etab, cast.prof.user_id, "prof", &b, t(9, 13)).await, Err(EntDbError::Forbidden)));
    // Déséquilibre, ligne double, une seule ligne, pièce manquante, journal des ventes, compte inconnu ou inactif.
    invalide(saisir(od(vec![ligne("627000", 100, 0), ligne("512000", 0, 99)], Some("P"), None, jour)).await);
    invalide(saisir(od(vec![ligne("627000", 100, 100), ligne("512000", 0, 0)], Some("P"), None, jour)).await);
    invalide(saisir(od(vec![ligne("627000", 100, 0)], Some("P"), None, jour)).await);
    invalide(saisir(od(vec![ligne("627000", 100, 0), ligne("512000", 0, 100)], None, None, jour)).await);
    invalide(saisir(od(vec![ligne("627000", 100, 0), ligne("512000", 0, 100)], Some("P"), Some("VT"), jour)).await);
    invalide(saisir(od(vec![ligne("627000", 100, 0), ligne("999999", 0, 100)], Some("P"), None, jour)).await);
    invalide(saisir(od(vec![ligne("627000", 100, 0), ligne("411000", 0, 100)], Some("P"), None, jour)).await); // collectif sans tiers
    // R-CG12 : jamais sur une famille.
    let mut l = ligne("411000", 0, 100);
    l.tiers_id = Some(fam.id);
    invalide(saisir(od(vec![ligne("627000", 100, 0), l], Some("P"), None, jour)).await);
    // À-nouveaux : pas de pièce exigée.
    let an = saisir(od(vec![ligne("512000", 100, 0), ligne("110000", 0, 100)], None, Some("AN"), jour)).await.unwrap();
    assert_eq!(an.journal_code, "AN");
    // OD valide : brouillard, validation par un autre.
    let ok = saisir(od(vec![ligne("627000", 100, 0), ligne("512000", 0, 100)], Some("RIB-1"), None, jour)).await.unwrap();
    assert!(ok.saisie_manuelle && ok.etat == "brouillard" && ok.origine_type.is_none());
    // R-CG23 : une saisie sur un compte sensible (fonds propres) ne se valide pas par son auteur.
    let sensible = saisir(od(vec![ligne("512000", 100, 0), ligne("101000", 0, 100)], Some("PV-AG"), None, jour)).await.unwrap();
    assert!(matches!(
        ent.cg_valider_a(c.etab, c.sec, SEC, &ValiderBody { ecriture_ids: vec![sensible.id] }, t(9, 14)).await,
        Err(EntDbError::Refus(crate::service::RefusMetier::Interdit, _))
    ));
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![sensible.id] }, t(9, 14)).await.unwrap();
    // Une saisie ordinaire peut être validée par son auteur, sous le seuil (5 000 000 de centimes).
    ent.cg_valider_a(c.etab, c.sec, SEC, &ValiderBody { ecriture_ids: vec![ok.id] }, t(9, 14)).await.unwrap();
    // Au dessus du seuil : un autre valide.
    let gros = saisir(od(vec![ligne("627000", 5_000_000, 0), ligne("512000", 0, 5_000_000)], Some("P-GROS"), None, jour)).await.unwrap();
    assert!(ent.cg_valider_a(c.etab, c.sec, SEC, &ValiderBody { ecriture_ids: vec![gros.id] }, t(9, 14)).await.is_err());
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![gros.id] }, t(9, 14)).await.unwrap();
}

#[tokio::test]
async fn contrepassation_et_balance() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let e = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000), false, t(9, 13)).await.unwrap();
    let v = ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![e.id] }, t(9, 14)).await.unwrap().remove(0);
    let corps = ContrepasserBody { motif: "Erreur de tarif".into(), date: None };
    // Brouillard : pas de contrepassation ; motif exigé.
    let b = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 100, 0), false, t(9, 13)).await.unwrap();
    en_conflit(ent.cg_contrepasser_a(c.etab, c.compta, COMPTA, b.id, &corps, t(9, 15)).await);
    invalide(ent.cg_contrepasser_a(c.etab, c.compta, COMPTA, v.id, &ContrepasserBody { motif: "x".into(), date: None }, t(9, 15)).await);
    assert!(matches!(ent.cg_contrepasser_a(c.etab, cast.prof.user_id, "prof", v.id, &corps, t(9, 15)).await, Err(EntDbError::Forbidden)));
    let cp = ent.cg_contrepasser_a(c.etab, c.compta, COMPTA, v.id, &corps, t(9, 15)).await.unwrap();
    assert_eq!((cp.etat.as_str(), cp.contrepasse_ecriture_id, cp.journal_code.as_str()), ("validee", Some(v.id), "VT"));
    assert_eq!(cp.date_ecriture, d(2026, 12, 9), "datée du jour (Europe/Paris)");
    assert!(cp.libelle.starts_with("Contrepassation VT-1"));
    assert!(cp.numero.unwrap() > v.numero.unwrap());
    // Lignes inversées.
    for l in &v.lignes {
        let inv = cp.lignes.iter().find(|x| x.ordre == l.ordre).unwrap();
        assert_eq!((inv.debit_centimes, inv.credit_centimes), (l.credit_centimes, l.debit_centimes));
        assert_eq!(inv.compte_numero, l.compte_numero);
    }
    en_conflit(ent.cg_contrepasser_a(c.etab, c.compta, COMPTA, v.id, &corps, t(9, 16)).await);
    en_conflit(ent.cg_contrepasser_a(c.etab, c.compta, COMPTA, cp.id, &corps, t(9, 16)).await);
    // La balance : débit = crédit, et les comptes de la facture sont soldés par la contrepassation.
    let bal = ent.cg_balance_a(c.etab, c.compta, COMPTA, c.exercice).await.unwrap();
    assert_eq!(bal.iter().map(|l| l.debit_centimes).sum::<i64>(), bal.iter().map(|l| l.credit_centimes).sum::<i64>());
    let l706 = bal.iter().find(|l| l.compte_numero == "706100").unwrap();
    assert_eq!((l706.debit_centimes, l706.credit_centimes), (10_000, 10_000));
    // Liste filtrée.
    let valides = ent.cg_ecritures_a(c.etab, c.compta, COMPTA, c.exercice, Some("validee"), Some("VT")).await.unwrap();
    assert_eq!(valides.len(), 2);
    assert_eq!(ent.cg_ecritures_a(c.etab, c.compta, COMPTA, c.exercice, Some("brouillard"), None).await.unwrap().len(), 1);
    invalide(ent.cg_ecritures_a(c.etab, c.compta, COMPTA, c.exercice, Some("x"), None).await);
}

#[tokio::test]
async fn cloture_de_periode() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let ex = ent.cg_exercices_a(c.etab, c.compta, COMPTA).await.unwrap().remove(0);
    let p = |i: usize| ex.periodes[i].id;
    // Dans l'ordre seulement.
    en_conflit(ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(1), t(9, 14)).await);
    // Un brouillard daté dans la période bloque sa clôture.
    let b = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 9, 15), fam.id, 1_000, 0), false, t(9, 13)).await.unwrap();
    en_conflit(ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(0), t(9, 14)).await);
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![b.id] }, t(9, 14)).await.unwrap();
    assert_eq!(ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(0), t(9, 15)).await.unwrap().etat, "close");
    en_conflit(ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(0), t(9, 15)).await);
    // R-CG8 : un fait daté dans la période close se date dans la première période ouverte, sa date d'origine conservée.
    let tard = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 9, 20), fam.id, 500, 0), false, t(9, 16)).await.unwrap();
    assert_eq!((tard.date_ecriture, tard.date_piece), (d(2026, 10, 1), Some(d(2026, 9, 20))));
    // Une saisie manuelle n'est pas reportée en silence.
    let l = |n: &str, dd, cc| LigneOdBody { compte_numero: n.into(), section_activite_id: None, tiers_id: None, libelle: None, debit_centimes: dd, credit_centimes: cc, echeance: None };
    en_conflit(
        ent.cg_saisir_od_a(c.etab, c.sec, SEC, &SaisirOdBody { journal_code: None, date_ecriture: d(2026, 9, 25), date_piece: None, piece_ref: Some("P".into()), libelle: "x".into(), lignes: vec![l("627000", 1, 0), l("512000", 0, 1)] }, t(9, 16)).await,
    );
    // La base refuse l'écriture validée dans une période close, et la réouverture.
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_periode SET etat = 'ouverte', close_le = NULL, close_par_user_id = NULL WHERE id = '{}'", p(0))).await;
    assert!(m.contains("ne se rouvre pas") || m.contains("check"), "{m}");
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_ecriture SET etat = 'validee', numero = 77, valide_le = now(), valide_par_user_id = '{}', empreinte = repeat('b', 64), date_ecriture = DATE '2026-09-20' WHERE id = '{}'", c.compta, tard.id)).await;
    assert!(m.contains("période") || m.contains("close"), "{m}");
    assert!(ent.cg_exercices_a(c.etab, c.compta, COMPTA).await.unwrap()[0].periodes[0].etat == "close");
}

#[tokio::test]
async fn integrite_detecte_les_alterations() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let mut ids = Vec::new();
    for i in 0..4 {
        ids.push(ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5 + i), fam.id, 1_000, 0), false, t(9, 13)).await.unwrap().id);
    }
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: ids.clone() }, t(9, 14)).await.unwrap();
    let propre = ent.cg_verifier_integrite_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15)).await.unwrap();
    assert_eq!((propre.ecritures_controlees, propre.anomalies.len()), (4, 0));
    // Altérations faites hors du service, déclencheurs coupés (administrateur de base).
    let mut cx = ent.pool_verif().acquire().await.unwrap();
    sqlx::query("SET session_replication_role = replica").execute(&mut *cx).await.unwrap();
    sqlx::query("UPDATE ent_cg_ecriture_ligne SET debit_centimes = debit_centimes + 1 WHERE ecriture_id = $1 AND debit_centimes > 0").bind(ids[0]).execute(&mut *cx).await.unwrap();
    sqlx::query("UPDATE ent_cg_ecriture SET numero = 9 WHERE id = $1").bind(ids[3]).execute(&mut *cx).await.unwrap();
    sqlx::query("SET session_replication_role = DEFAULT").execute(&mut *cx).await.unwrap();
    drop(cx);
    let r = ent.cg_verifier_integrite_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16)).await.unwrap();
    let a = |code: &str, n: i64| r.anomalies.iter().any(|x| x.code == code && x.numero == Some(n));
    assert!(a("desequilibre", 1) && a("empreinte_invalide", 1), "{:?}", r.anomalies);
    assert!(a("trou_numerotation", 9) && a("empreinte_invalide", 9), "{:?}", r.anomalies);
    let gestes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE action = 'integrite_controlee'").fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(gestes, 2);
}

#[tokio::test]
async fn schemas_figes_et_gestes_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else { return };
    let _c = cadre_cg(&ent, &cast).await;
    for sql in [
        "UPDATE ent_cg_schema_ligne SET sens = 'D'",
        "DELETE FROM ent_cg_schema_ligne",
        "DELETE FROM ent_cg_schema",
        "UPDATE ent_cg_schema SET type_fait = 'autre_chose'",
        "UPDATE ent_cg_geste SET action = 'entite_creee'",
        "DELETE FROM ent_cg_geste",
        "UPDATE ent_cg_compteur SET valeur = 0 WHERE valeur > 0",
    ] {
        // Le compteur n'existe qu'après une validation : cet UPDATE ne touche alors aucune ligne, sans erreur.
        if sql.contains("ent_cg_compteur") {
            continue;
        }
        let m = sql_echoue(&ent, sql).await;
        assert!(m.contains("schéma comptable") || m.contains("ajout seul"), "{sql} : {m}");
    }
    // Un compte référencé par une écriture ne se supprime pas ; un tiers non plus (RESTRICT).
    let m = sql_echoue(&ent, "DELETE FROM ent_cg_compte WHERE numero = '512000'").await;
    assert!(!m.is_empty(), "{m}");
}

/// §35.5 FEC : seules les écritures validées, dans l'ordre de validation, tiers par leur numéro, fichier conforme au validateur ;
/// droit `comptabilite.exporter` distinct ; exercice provisoire tant qu'il n'est pas clos.
#[tokio::test]
async fn fec_ecritures_validees_conforme() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.compta, &["comptabilite.exporter"]).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000), false, t(9, 13)).await.unwrap();
    let b = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 45_50, 0), false, t(9, 13)).await.unwrap();
    // Un brouillard n'apparaît pas au FEC.
    ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 7), fam.id, 100, 0), false, t(9, 13)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![a.id, b.id] }, t(9, 14)).await.unwrap();

    // Droit : la validation ne donne pas l'export ; un professeur n'a rien.
    assert!(matches!(ent.cg_fec_a(c.etab, c.sec, SEC, c.exercice, t(9, 15)).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.cg_fec_a(c.etab, cast.prof.user_id, "prof", c.exercice, t(9, 15)).await, Err(EntDbError::Forbidden)));
    invalide(ent.cg_fec_a(c.etab, c.compta, COMPTA, Uuid::new_v4(), t(9, 15)).await);

    let fec = ent.cg_fec_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15)).await.unwrap();
    assert_eq!(fec.nom_fichier, "123456789FEC20270831.txt");
    assert!(fec.provisoire);
    assert_eq!(fec.nb_ecritures, 2);
    assert_eq!(fec.controles, Vec::<String>::new(), "{}", fec.contenu);
    let lignes: Vec<Vec<&str>> = fec.contenu.lines().skip(1).map(|l| l.split('\t').collect()).collect();
    assert_eq!(lignes.len() as i64, fec.nb_lignes);
    assert!(lignes.iter().all(|l| l.len() == 18 && l[0] == "VT"));
    // Tiers par numéro, jamais par nom.
    let client = lignes.iter().find(|l| l[4] == "411000").unwrap();
    assert_eq!(client[6], fam.numero);
    assert_eq!(client[7], format!("Payeur {}", fam.numero));
    // Le total de la première facture : 90 € dus, 100 € de produit, 10 € de réduction.
    assert!(lignes.iter().any(|l| l[4] == "706100" && l[12] == "100,00"));
    assert!(lignes.iter().any(|l| l[4] == "709000" && l[11] == "10,00"));
    // Intégrité : le geste est tracé en ajout seul.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action = 'fec_produit'")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 1);
}

/// CG13a : pré-clôture (contrôles), clôture définitive avec à-nouveaux = solde de sortie (bilan et résultat), exercice clos
/// immuable, double clôture et saisie dans l'exercice clos refusées ; droit `comptabilite.parametrer` exigé.
#[tokio::test]
async fn cloture_exercice_et_a_nouveaux() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000), false, t(9, 13)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![a.id] }, t(9, 14)).await.unwrap();

    // Contrôles rouges : périodes ouvertes, pas d'exercice suivant.
    let pre = ent.cg_preparer_cloture_a(c.etab, c.compta, COMPTA, c.exercice).await.unwrap();
    assert!(!pre.pret);
    assert_eq!(pre.resultat_centimes, 9_000);
    let rouge: Vec<&str> = pre.controles.iter().filter(|x| !x.ok).map(|x| x.code.as_str()).collect();
    assert_eq!(rouge, vec!["periodes_closes", "exercice_suivant"]);
    en_conflit(ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 15)).await);
    interdit(ent.cg_cloturer_exercice_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15)).await);
    invalide(ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, Uuid::new_v4(), t(9, 15)).await);

    let suivant = ent
        .cg_ouvrir_exercice_a(c.etab, c.sec, SEC, &OuvrirExerciceBody { du: d(2027, 9, 1), au: d(2028, 8, 31) }, t(9, 16))
        .await
        .unwrap();
    let ex = ent.cg_exercices_a(c.etab, c.compta, COMPTA).await.unwrap().into_iter().find(|e| e.id == c.exercice).unwrap();
    for p in &ex.periodes {
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p.id, t(9, 17)).await.unwrap();
    }
    let pre = ent.cg_preparer_cloture_a(c.etab, c.compta, COMPTA, c.exercice).await.unwrap();
    assert!(pre.pret, "{pre:?}");

    let r = ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 18)).await.unwrap();
    assert_eq!((r.prochain_exercice_id, r.nb_lignes, r.resultat_centimes), (suivant.id, 2, 9_000));
    let an = r.ecriture_a_nouveaux_id.expect("écriture d'à-nouveaux");
    let e = ent.cg_ecriture_a(c.etab, c.compta, COMPTA, an).await.unwrap();
    assert_eq!((e.etat.as_str(), e.date_ecriture), ("validee", d(2027, 9, 1)));
    let bal = ent.cg_balance_a(c.etab, c.compta, COMPTA, suivant.id).await.unwrap();
    let cl = bal.iter().find(|l| l.compte_numero == "411000").expect("411 reporté");
    assert_eq!((cl.debit_centimes, cl.credit_centimes), (9_000, 0));
    let res = bal.iter().find(|l| l.compte_numero == "120000").expect("résultat reporté");
    assert_eq!((res.debit_centimes, res.credit_centimes), (0, 9_000));
    assert!(bal.iter().all(|l| !l.compte_numero.starts_with(['6', '7'])), "aucun compte de gestion reporté");
    // Le report du 411 garde son tiers.
    let avec_tiers: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_ecriture_ligne WHERE ecriture_id = $1 AND tiers_id = $2")
        .bind(an)
        .bind(fam.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(avec_tiers, 1);

    // L'exercice est clos et immuable ; ni double clôture, ni réouverture, ni saisie datée dedans.
    let ex = ent.cg_exercices_a(c.etab, c.compta, COMPTA).await.unwrap().into_iter().find(|e| e.id == c.exercice).unwrap();
    assert_eq!(ex.etat, "clos");
    en_conflit(ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 19)).await);
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_exercice SET etat = 'ouvert', clos_le = NULL, clos_par_user_id = NULL WHERE id = '{}'", c.exercice)).await;
    assert!(m.contains("clos") || m.contains("immuable"), "{m}");
    let l = |n: &str, dd, cc| LigneOdBody { compte_numero: n.into(), section_activite_id: None, tiers_id: None, libelle: None, debit_centimes: dd, credit_centimes: cc, echeance: None };
    en_conflit(
        ent.cg_saisir_od_a(c.etab, c.sec, SEC, &SaisirOdBody { journal_code: None, date_ecriture: d(2027, 8, 20), date_piece: None, piece_ref: Some("P".into()), libelle: "x".into(), lignes: vec![l("627000", 1, 0), l("512000", 0, 1)] }, t(9, 20)).await,
    );
    let gestes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action IN ('a_nouveaux_generes', 'exercice_cloture')")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(gestes, 2);
}

/// CG18 : reprise de la balance d'ouverture (écart zéro avec les totaux déclarés, comptes de bilan, tiers par numéro, une seule fois).
#[tokio::test]
async fn reprise_de_la_balance_d_ouverture() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let l = |n: &str, t: Option<&str>, dd, cc| LigneRepriseBody { compte_numero: n.into(), tiers_numero: t.map(String::from), debit_centimes: dd, credit_centimes: cc };
    let corps = |total_d, total_c, lignes| ReprendreBalanceBody { reference: "Balance 2026-08-31".into(), total_debit_centimes: total_d, total_credit_centimes: total_c, lignes };
    let bonnes = vec![l("411000", Some(fam.numero.as_str()), 1_200_00, 0), l("512000", None, 3_000_00, 0), l("101000", None, 0, 4_200_00)];
    interdit(ent.cg_reprendre_balance_a(c.etab, c.compta, COMPTA, c.exercice, &corps(4_200_00, 4_200_00, bonnes.clone()), t(9, 15)).await);
    // Écart avec la balance officielle, déséquilibre, compte de gestion, tiers manquant ou inconnu : refusés, rien d'écrit.
    invalide(ent.cg_reprendre_balance_a(c.etab, c.sec, SEC, c.exercice, &corps(4_300_00, 4_200_00, bonnes.clone()), t(9, 15)).await);
    invalide(ent.cg_reprendre_balance_a(c.etab, c.sec, SEC, c.exercice, &corps(4_200_00, 4_200_00, vec![l("512000", None, 100, 0), l("101000", None, 0, 90)]), t(9, 15)).await);
    invalide(ent.cg_reprendre_balance_a(c.etab, c.sec, SEC, c.exercice, &corps(100, 100, vec![l("606100", None, 100, 0), l("101000", None, 0, 100)]), t(9, 15)).await);
    invalide(ent.cg_reprendre_balance_a(c.etab, c.sec, SEC, c.exercice, &corps(1_200_00, 1_200_00, vec![l("411000", None, 1_200_00, 0), l("101000", None, 0, 1_200_00)]), t(9, 15)).await);
    invalide(ent.cg_reprendre_balance_a(c.etab, c.sec, SEC, c.exercice, &corps(1_200_00, 1_200_00, vec![l("411000", Some("C999999"), 1_200_00, 0), l("101000", None, 0, 1_200_00)]), t(9, 15)).await);
    let r = ent.cg_reprendre_balance_a(c.etab, c.sec, SEC, c.exercice, &corps(4_200_00, 4_200_00, bonnes.clone()), t(9, 16)).await.unwrap();
    assert_eq!((r.nb_lignes, r.total_centimes), (3, 4_200_00));
    let e = ent.cg_ecriture_a(c.etab, c.compta, COMPTA, r.ecriture_id).await.unwrap();
    assert_eq!((e.etat.as_str(), e.date_ecriture), ("validee", d(2026, 9, 1)));
    let bal = ent.cg_balance_a(c.etab, c.compta, COMPTA, c.exercice).await.unwrap();
    assert_eq!(bal.iter().map(|x| x.debit_centimes).sum::<i64>(), 4_200_00);
    assert_eq!(bal.iter().find(|x| x.compte_numero == "411000").unwrap().debit_centimes, 1_200_00);
    // Une seule fois.
    en_conflit(ent.cg_reprendre_balance_a(c.etab, c.sec, SEC, c.exercice, &corps(4_200_00, 4_200_00, bonnes), t(9, 17)).await);
}

/// CG16a : sceau posé sur un exercice propre, ajout seul, contrôle conforme puis altération (déclencheurs coupés) détectée.
#[tokio::test]
async fn sceaux_d_inalterabilite() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    invalide(ent.cg_sceller_a(c.etab, c.sec, SEC, c.exercice, t(9, 12)).await);
    let mut ids = Vec::new();
    for i in 0..3 {
        ids.push(ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5 + i), fam.id, 1_000, 0), false, t(9, 13)).await.unwrap().id);
    }
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: ids.clone() }, t(9, 14)).await.unwrap();
    interdit(ent.cg_sceller_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15)).await);
    let s1 = ent.cg_sceller_a(c.etab, c.sec, SEC, c.exercice, t(9, 15)).await.unwrap();
    assert_eq!((s1.numero, s1.nb_ecritures, s1.nb_journaux), (1, 3, 1));
    let ctl = ent.cg_controler_sceaux_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16)).await.unwrap();
    assert_eq!(ctl.len(), 1);
    assert!(ctl[0].conforme, "{:?}", ctl[0].anomalies);
    // L'archive est vérifiée par l'outil autonome, sans la base : propre, puis altérée hors ligne.
    donner(&ent, c.etab, c.compta, &["comptabilite.exporter"]).await;
    interdit(ent.cg_archive_a(c.etab, c.sec, SEC, c.exercice, t(9, 16)).await);
    let archive = ent.cg_archive_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16)).await.unwrap();
    assert_eq!((archive.ecritures.len(), archive.sceaux.len()), (3, 1));
    let json = serde_json::to_string(&archive).unwrap();
    let lue: ent_verif::Archive = serde_json::from_str(&json).unwrap();
    assert_eq!(ent_verif::verifier(&lue), Vec::<String>::new());
    let mut alteree: ent_verif::Archive = serde_json::from_str(&json).unwrap();
    alteree.ecritures[1].lignes[0].debit_centimes += 1;
    assert!(!ent_verif::verifier(&alteree).is_empty());
    // Ajout seul en base.
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_sceau SET nb_ecritures = 9 WHERE id = '{}'", s1.id)).await;
    assert!(m.contains("ajout seul"), "{m}");
    let m = sql_echoue(&ent, &format!("DELETE FROM ent_cg_sceau_tete WHERE sceau_id = '{}'", s1.id)).await;
    assert!(m.contains("ajout seul"), "{m}");
    // Une écriture ajoutée après le sceau n'altère pas le premier ; un second sceau prend le numéro suivant.
    let n = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 9), fam.id, 500, 0), false, t(9, 17)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![n.id] }, t(9, 18)).await.unwrap();
    assert!(ent.cg_controler_sceaux_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 19)).await.unwrap()[0].conforme);
    assert_eq!(ent.cg_sceller_a(c.etab, c.sec, SEC, c.exercice, t(9, 20)).await.unwrap().numero, 2);
    // Altération hors du service (déclencheurs coupés) : la tête du premier sceau ne correspond plus.
    {
        let mut cx = ent.pool_verif().acquire().await.unwrap();
        sqlx::query("SET session_replication_role = replica").execute(&mut *cx).await.unwrap();
        sqlx::query("UPDATE ent_cg_ecriture SET empreinte = repeat('c', 64) WHERE id = $1").bind(n.id).execute(&mut *cx).await.unwrap();
        sqlx::query("SET session_replication_role = DEFAULT").execute(&mut *cx).await.unwrap();
    }
    let ctl = ent.cg_controler_sceaux_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 21)).await.unwrap();
    assert!(ctl.iter().any(|x| !x.conforme && x.anomalies.iter().any(|a| a.contains("a changé"))), "{ctl:?}");
    // Un sceau n'est plus posé sur un exercice dont l'intégrité est rompue.
    en_conflit(ent.cg_sceller_a(c.etab, c.sec, SEC, c.exercice, t(9, 22)).await);
}

/// CG11 : clé de répartition (poids, même axe), application à une ligne en parts exactes, unités d'œuvre, coûts de revient et
/// synthèse (somme analytique = somme comptable).
#[tokio::test]
async fn cles_unites_et_synthese_analytique() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let axes = ent.cg_axes_a(c.etab, c.sec, SEC).await.unwrap();
    let activite = axes.iter().find(|a| a.code == "activite").unwrap();
    let section = |code: &str| activite.sections.iter().find(|s| s.code == code).unwrap().id;
    let (resto, ens) = (section("restauration"), section("enseignement"));
    let sejour = ent
        .cg_creer_section_a(c.etab, c.sec, SEC, &CreerSectionBody { axe_code: "sejour".into(), code: "rome".into(), libelle: "Rome".into() }, t(9, 20))
        .await
        .unwrap();
    let cle = |code: &str, mode: &str, parts: Vec<(Uuid, i64)>| DefinirCleBody {
        code: code.into(),
        libelle: "Clé de test".into(),
        mode: mode.into(),
        parts: parts.into_iter().map(|(section_id, poids)| ClePartBody { section_id, poids }).collect(),
    };
    // Contrôles de la clé : droit, mode, deux sections au moins, poids positifs, même axe.
    interdit(ent.cg_definir_cle_a(c.etab, c.compta, COMPTA, &cle("surface", "surface", vec![(resto, 3), (ens, 1)]), t(9, 21)).await);
    invalide(ent.cg_definir_cle_a(c.etab, c.sec, SEC, &cle("surface", "autre", vec![(resto, 3), (ens, 1)]), t(9, 21)).await);
    invalide(ent.cg_definir_cle_a(c.etab, c.sec, SEC, &cle("surface", "surface", vec![(resto, 3)]), t(9, 21)).await);
    invalide(ent.cg_definir_cle_a(c.etab, c.sec, SEC, &cle("surface", "surface", vec![(resto, 3), (ens, 0)]), t(9, 21)).await);
    invalide(ent.cg_definir_cle_a(c.etab, c.sec, SEC, &cle("surface", "surface", vec![(resto, 3), (sejour.id, 1)]), t(9, 21)).await);
    let k = ent.cg_definir_cle_a(c.etab, c.sec, SEC, &cle("surface", "surface", vec![(resto, 3), (ens, 1)]), t(9, 21)).await.unwrap();
    assert_eq!(k.parts.len(), 2);
    // Redéfinir remplace.
    let k2 = ent.cg_definir_cle_a(c.etab, c.sec, SEC, &cle("surface", "surface", vec![(resto, 3), (ens, 1)]), t(9, 22)).await.unwrap();
    assert_eq!(k2.id, k.id);
    assert_eq!(ent.cg_cles_a(c.etab, c.sec, SEC).await.unwrap().len(), 1);

    // 100,01 € de charge commune, répartis 3/1 : 75,01 et 25,00 (somme exacte).
    let l = |n: &str, dd, cc| LigneOdBody { compte_numero: n.into(), section_activite_id: None, tiers_id: None, libelle: None, debit_centimes: dd, credit_centimes: cc, echeance: None };
    let e = ent
        .cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &SaisirOdBody { journal_code: None, date_ecriture: d(2026, 10, 5), date_piece: None, piece_ref: Some("F-9".into()), libelle: "Énergie".into(), lignes: vec![l("606100", 10_001, 0), l("512000", 0, 10_001)] },
            t(9, 23),
        )
        .await
        .unwrap();
    let ligne = e.lignes.iter().find(|x| x.compte_numero == "606100").unwrap().id;
    invalide(ent.cg_appliquer_cle_a(c.etab, c.sec, SEC, ligne, "inconnue", t(10, 1)).await);
    ent.cg_appliquer_cle_a(c.etab, c.sec, SEC, ligne, "surface", t(10, 1)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![e.id] }, t(10, 2)).await.unwrap();
    // Plus de clé sur une ligne validée.
    en_conflit(ent.cg_appliquer_cle_a(c.etab, c.sec, SEC, ligne, "surface", t(10, 3)).await);

    // Unités d'œuvre et coût de revient : 75,01 € pour 50 repas = 1,50 € (arrondi).
    let unite = |section_id, code: &str, quantite| SaisirUniteBody { section_id, code: code.into(), quantite };
    invalide(ent.cg_saisir_unite_a(c.etab, c.sec, SEC, c.exercice, &unite(resto, "kilo", 5), t(10, 3)).await);
    invalide(ent.cg_saisir_unite_a(c.etab, c.sec, SEC, c.exercice, &unite(resto, "repas", 0), t(10, 3)).await);
    ent.cg_saisir_unite_a(c.etab, c.sec, SEC, c.exercice, &unite(resto, "repas", 40), t(10, 3)).await.unwrap();
    ent.cg_saisir_unite_a(c.etab, c.sec, SEC, c.exercice, &unite(resto, "repas", 50), t(10, 4)).await.unwrap();
    let syn = ent.cg_synthese_a(c.etab, c.sec, SEC, c.exercice, "activite").await.unwrap();
    let r = syn.sections.iter().find(|x| x.section_code == "restauration").unwrap();
    let en = syn.sections.iter().find(|x| x.section_code == "enseignement").unwrap();
    assert_eq!((r.charges_centimes, en.charges_centimes), (7_501, 2_500));
    assert_eq!(r.resultat_centimes, -7_501);
    assert_eq!(r.couts, vec![CoutUniteDto { unite: "repas".into(), quantite: 50, cout_unitaire_centimes: 150 }]);
    assert_eq!((syn.charges_non_reparties_centimes, syn.produits_non_repartis_centimes), (0, 0));
    assert_eq!(syn.sections.iter().map(|x| x.charges_centimes).sum::<i64>(), 10_001, "somme analytique = somme comptable");
}

/// CG13b : comptes annuels équilibrés, figés seulement après la clôture, immuables, repris en N-1 par l'exercice suivant.
#[tokio::test]
async fn comptes_annuels_figes_et_n_moins_1() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000), false, t(9, 13)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![a.id] }, t(9, 14)).await.unwrap();
    assert!(ent.cg_etats_a(c.etab, c.compta, COMPTA, c.exercice).await.unwrap().is_none());
    interdit(ent.cg_generer_etats_a(c.etab, cast.prof.user_id, "prof", c.exercice, t(9, 15)).await);
    let e1 = ent.cg_generer_etats_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15)).await.unwrap();
    assert_eq!((e1.version, e1.total_actif_centimes, e1.total_passif_centimes, e1.resultat_centimes), (1, 9_000, 9_000, 9_000));
    assert!(e1.lignes.iter().all(|l| l.montant_n1_centimes.is_none()));
    let e2 = ent.cg_generer_etats_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16)).await.unwrap();
    assert_eq!(e2.version, 2);
    // Pas de figeage avant la clôture, ni d'une version qui n'est pas la dernière.
    en_conflit(ent.cg_figer_etats_a(c.etab, c.sec, SEC, e2.id, t(9, 17)).await);
    let suivant = ent
        .cg_ouvrir_exercice_a(c.etab, c.sec, SEC, &OuvrirExerciceBody { du: d(2027, 9, 1), au: d(2028, 8, 31) }, t(9, 17))
        .await
        .unwrap();
    let ex = ent.cg_exercices_a(c.etab, c.compta, COMPTA).await.unwrap().into_iter().find(|e| e.id == c.exercice).unwrap();
    for p in &ex.periodes {
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p.id, t(9, 18)).await.unwrap();
    }
    ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 19)).await.unwrap();
    en_conflit(ent.cg_figer_etats_a(c.etab, c.sec, SEC, e1.id, t(9, 20)).await);
    let fige = ent.cg_figer_etats_a(c.etab, c.sec, SEC, e2.id, t(9, 20)).await.unwrap();
    assert_eq!(fige.etat, "fige");
    en_conflit(ent.cg_figer_etats_a(c.etab, c.sec, SEC, e2.id, t(9, 21)).await);
    en_conflit(ent.cg_generer_etats_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 21)).await);
    assert_eq!(ent.cg_etats_a(c.etab, c.compta, COMPTA, c.exercice).await.unwrap().unwrap().id, e2.id);
    // Immuable en base.
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_etat_annuel_ligne SET montant_centimes = 1 WHERE etat_id = '{}'", e2.id)).await;
    assert!(m.contains("figés"), "{m}");
    let m = sql_echoue(&ent, &format!("DELETE FROM ent_cg_etat_annuel WHERE id = '{}'", e2.id)).await;
    assert!(m.contains("figés"), "{m}");
    // L'exercice suivant : à-nouveaux validés, ses comptes reprennent N-1 tel quel.
    let n = ent.cg_generer_etats_a(c.etab, c.compta, COMPTA, suivant.id, t(9, 22)).await.unwrap();
    let creances = n.lignes.iter().find(|l| l.code == "creances").unwrap();
    assert_eq!((creances.montant_centimes, creances.montant_n1_centimes), (9_000, Some(9_000)));
    let prod = n.lignes.iter().find(|l| l.code == "produits_70");
    assert!(prod.is_none(), "aucun produit dans l'exercice suivant : le poste de gestion n'existe pas");
}

/// CG8b : un export FEC conservé a un numéro continu par exercice, se relit à l'identique, ne s'altère ni ne se supprime en base,
/// s'annule avec motif ; le droit `comptabilite.exporter` est exigé partout.
#[tokio::test]
async fn fec_conserve_numero_identique_annulation() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.compta, &["comptabilite.exporter"]).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000), false, t(9, 13)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![a.id] }, t(9, 14)).await.unwrap();

    assert!(matches!(ent.cg_fec_enregistrer_a(c.etab, c.sec, SEC, c.exercice, t(9, 15)).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.cg_fec_liste_a(c.etab, c.sec, SEC, c.exercice).await, Err(EntDbError::Forbidden)));
    invalide(ent.cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, Uuid::new_v4(), t(9, 15)).await);

    let un = ent.cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15)).await.unwrap();
    let deux = ent.cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16)).await.unwrap();
    assert_eq!((un.numero, deux.numero), (1, 2));
    assert_eq!(un.empreinte, deux.empreinte, "même base, même fichier");
    assert_eq!(un.nb_anomalies, 0);
    // Nouvelle écriture validée : le fichier change, la copie conservée non.
    let b = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 45_50, 0), false, t(9, 17)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![b.id] }, t(9, 18)).await.unwrap();
    let trois = ent.cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 19)).await.unwrap();
    assert_eq!(trois.numero, 3);
    assert_ne!(trois.empreinte, un.empreinte);
    let relu = ent.cg_fec_telecharger_a(c.etab, c.compta, COMPTA, un.id, t(9, 20)).await.unwrap();
    assert_eq!(relu.export.empreinte, un.empreinte);
    assert_eq!(relu.contenu.lines().count(), 3, "en-tête et les deux lignes de la première écriture");
    let liste = ent.cg_fec_liste_a(c.etab, c.compta, COMPTA, c.exercice).await.unwrap();
    assert_eq!(liste.iter().map(|e| e.numero).collect::<Vec<_>>(), vec![3, 2, 1]);

    // Immuabilité en base : contenu, suppression refusés ; seule l'annulation passe.
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_fec SET contenu = 'x' WHERE id = '{}'", un.id)).await;
    assert!(m.contains("FEC"), "{m}");
    let m = sql_echoue(&ent, &format!("DELETE FROM ent_cg_fec WHERE id = '{}'", un.id)).await;
    assert!(m.contains("FEC"), "{m}");
    // Une altération qui contournerait la garde est détectée à la relecture.
    {
        let mut cx = ent.pool_verif().acquire().await.unwrap();
        sqlx::query("SET session_replication_role = replica").execute(&mut *cx).await.unwrap();
        sqlx::query("UPDATE ent_cg_fec SET contenu = contenu || 'x' WHERE id = $1").bind(deux.id).execute(&mut *cx).await.unwrap();
        sqlx::query("SET session_replication_role = DEFAULT").execute(&mut *cx).await.unwrap();
    }
    en_conflit(ent.cg_fec_telecharger_a(c.etab, c.compta, COMPTA, deux.id, t(9, 21)).await);

    // Annulation : motif exigé, une seule fois ; l'export reste consultable.
    invalide(ent.cg_fec_annuler_a(c.etab, c.compta, COMPTA, un.id, "  ", t(9, 22)).await);
    let annule = ent.cg_fec_annuler_a(c.etab, c.compta, COMPTA, un.id, "export de test", t(9, 22)).await.unwrap();
    assert_eq!(annule.annule_motif.as_deref(), Some("export de test"));
    en_conflit(ent.cg_fec_annuler_a(c.etab, c.compta, COMPTA, un.id, "encore", t(9, 23)).await);
    ent.cg_fec_telecharger_a(c.etab, c.compta, COMPTA, un.id, t(10, 1)).await.unwrap();
    let quatre = ent.cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, c.exercice, t(10, 2)).await.unwrap();
    assert_eq!(quatre.numero, 4, "la numérotation reste continue après une annulation");
    let gestes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action IN ('fec_enregistre', 'fec_retelecharge', 'fec_annule')")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(gestes, 4 + 2 + 1);
}

/// Analytique à axes fixes (§16, migration 2965) : quatre axes et huit activités livrés avec l'entité ; répartition d'une ligne de
/// charge ou de produit en brouillard, exacte, d'un seul axe ; validation refusée si elle est partielle ; immuable une fois validée ;
/// réalisé par section sur les écritures validées.
#[tokio::test]
async fn analytique_axes_fixes_repartition_et_realise() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    // Axes livrés.
    let axes = ent.cg_axes_a(c.etab, c.sec, SEC).await.unwrap();
    assert_eq!(axes.iter().map(|a| a.code.as_str()).collect::<Vec<_>>(), vec!["activite", "pole", "sejour", "site"]);
    let activite = axes.iter().find(|a| a.code == "activite").unwrap();
    assert_eq!(activite.sections.len(), 8);
    let section = |code: &str| activite.sections.iter().find(|s| s.code == code).unwrap().id;
    let (resto, enseignement) = (section("restauration"), section("enseignement"));
    assert!(matches!(ent.cg_axes_a(c.etab, cast.prof.user_id, "prof").await, Err(EntDbError::Forbidden)));

    // Sections ajoutées : jamais d'axe ; code et libellé contrôlés ; doublon refusé.
    let sejour = ent
        .cg_creer_section_a(c.etab, c.sec, SEC, &CreerSectionBody { axe_code: "sejour".into(), code: "rome_2027".into(), libelle: "Voyage à Rome".into() }, t(9, 20))
        .await
        .unwrap();
    en_conflit(
        ent.cg_creer_section_a(c.etab, c.sec, SEC, &CreerSectionBody { axe_code: "sejour".into(), code: "rome_2027".into(), libelle: "x".into() }, t(9, 20)).await,
    );
    invalide(ent.cg_creer_section_a(c.etab, c.sec, SEC, &CreerSectionBody { axe_code: "libre".into(), code: "abc".into(), libelle: "x".into() }, t(9, 20)).await);
    invalide(ent.cg_creer_section_a(c.etab, c.sec, SEC, &CreerSectionBody { axe_code: "site".into(), code: "A B".into(), libelle: "x".into() }, t(9, 20)).await);

    // Une opération diverse de 100 € de charge, portée tout entière sur la restauration.
    let l = |n: &str, dd, cc, s| LigneOdBody { compte_numero: n.into(), section_activite_id: s, tiers_id: None, libelle: None, debit_centimes: dd, credit_centimes: cc, echeance: None };
    let od = |lignes| SaisirOdBody { journal_code: None, date_ecriture: d(2026, 10, 5), date_piece: None, piece_ref: Some("F-1".into()), libelle: "Denrées".into(), lignes };
    let e = ent.cg_saisir_od_a(c.etab, c.sec, SEC, &od(vec![l("606100", 10_000, 0, Some(resto)), l("512000", 0, 10_000, None)]), t(9, 21)).await.unwrap();
    // Une section sur un compte de bilan est refusée.
    invalide(ent.cg_saisir_od_a(c.etab, c.sec, SEC, &od(vec![l("606100", 500, 0, None), l("512000", 0, 500, Some(resto))]), t(9, 21)).await);
    // Répartition en deux parts (60 / 40), puis tentative partielle : refusée.
    let ligne = e.lignes.iter().find(|x| x.compte_numero == "606100").unwrap().id;
    let parts = |a, b| RepartirLigneBody {
        parts: vec![PartAnalytiqueBody { section_id: resto, montant_centimes: a }, PartAnalytiqueBody { section_id: enseignement, montant_centimes: b }],
    };
    invalide(ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &parts(6_000, 3_000), t(9, 22)).await);
    ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &parts(6_000, 4_000), t(9, 22)).await.unwrap();
    // Deux axes différents dans une même répartition : refusé.
    invalide(
        ent.cg_repartir_ligne_a(
            c.etab,
            c.sec,
            SEC,
            ligne,
            &RepartirLigneBody {
                parts: vec![PartAnalytiqueBody { section_id: resto, montant_centimes: 5_000 }, PartAnalytiqueBody { section_id: sejour.id, montant_centimes: 5_000 }],
            },
            t(9, 22),
        )
        .await,
    );
    // Un second axe (séjour) à 100 % s'ajoute sans toucher à l'activité.
    ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &RepartirLigneBody { parts: vec![PartAnalytiqueBody { section_id: sejour.id, montant_centimes: 10_000 }] }, t(9, 22))
        .await
        .unwrap();
    // Ligne de bilan : refusée.
    let banque = e.lignes.iter().find(|x| x.compte_numero == "512000").unwrap().id;
    invalide(ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, banque, &RepartirLigneBody { parts: vec![PartAnalytiqueBody { section_id: resto, montant_centimes: 10_000 }] }, t(9, 22)).await);

    // Validation par une autre personne ; ensuite, la répartition est immuable.
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![e.id] }, t(9, 23)).await.unwrap();
    en_conflit(ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &parts(5_000, 5_000), t(10, 0)).await);
    assert!(sqlx::query("DELETE FROM ent_cg_ecriture_analytique WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(ent.pool_verif())
        .await
        .is_err());

    // Réalisé : 60 € en restauration, 40 € en enseignement ; rien de non réparti sur l'axe activité.
    let r = ent.cg_realise_a(c.etab, c.compta, COMPTA, c.exercice, "activite").await.unwrap();
    let ligne_r = |code: &str| r.sections.iter().find(|s| s.section_code == code).unwrap();
    assert_eq!((ligne_r("restauration").charges_centimes, ligne_r("enseignement").charges_centimes), (6_000, 4_000));
    assert_eq!(ligne_r("internat").charges_centimes, 0);
    assert_eq!((r.charges_non_reparties_centimes, r.produits_non_repartis_centimes), (0, 0));
    // Sur l'axe pôle, tout reste à répartir.
    let p = ent.cg_realise_a(c.etab, c.compta, COMPTA, c.exercice, "pole").await.unwrap();
    assert_eq!(p.charges_non_reparties_centimes, 10_000);
    invalide(ent.cg_realise_a(c.etab, c.compta, COMPTA, c.exercice, "libre").await);

    // Une validation dont la répartition est partielle est refusée (tout ou rien).
    let e2 = ent.cg_saisir_od_a(c.etab, c.sec, SEC, &od(vec![l("606100", 1_000, 0, None), l("512000", 0, 1_000, None)]), t(10, 1)).await.unwrap();
    let l2 = e2.lignes.iter().find(|x| x.compte_numero == "606100").unwrap().id;
    sqlx::query("INSERT INTO ent_cg_ecriture_analytique (id, etablissement_id, ligne_id, section_id, montant_centimes) VALUES ($1, $2, $3, $4, 400)")
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(l2)
        .bind(resto)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    invalide(ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![e2.id] }, t(10, 2)).await);
}

/// Budget en versions (§10, migration 2966) : brouillon, lignes sur comptes 6 et 7, proposition, vote par une autre personne, version
/// figée, décision modificative, suivi voté / réalisé / disponible avec alerte à 80 %.
#[tokio::test]
async fn budget_versions_vote_et_suivi() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["budget.preparer"]).await;
    donner(&ent, c.etab, c.compta, &["budget.voter"]).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000), false, t(9, 13)).await.unwrap();
    let b = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 45_50, 0), false, t(9, 13)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![a.id, b.id] }, t(9, 14)).await.unwrap();

    // Droits : voter ne permet pas de préparer ; un professeur n'a rien.
    let corps = CreerBudgetBody { exercice_id: c.exercice, libelle: "Budget 2026-2027".into(), partir_du_realise_precedent: false };
    assert!(matches!(ent.cg_creer_budget_a(c.etab, c.compta, COMPTA, &corps, t(9, 15)).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.cg_budgets_a(c.etab, cast.prof.user_id, "prof", c.exercice).await, Err(EntDbError::Forbidden)));
    invalide(ent.cg_creer_budget_a(c.etab, c.sec, SEC, &CreerBudgetBody { libelle: " ".into(), ..corps.clone() }, t(9, 15)).await);
    invalide(ent.cg_creer_budget_a(c.etab, c.sec, SEC, &CreerBudgetBody { exercice_id: Uuid::new_v4(), ..corps.clone() }, t(9, 15)).await);

    let v1 = ent.cg_creer_budget_a(c.etab, c.sec, SEC, &corps, t(9, 15)).await.unwrap();
    assert_eq!((v1.version, v1.nature.as_str(), v1.etat.as_str()), (1, "initial", "brouillon"));
    // Une seule version en cours par exercice.
    en_conflit(ent.cg_creer_budget_a(c.etab, c.sec, SEC, &corps, t(9, 15)).await);
    let ligne = |num: &str, m: i64| LigneBudgetBody { compte_numero: num.into(), montant_centimes: m, commentaire: None };
    invalide(ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("512000", 5_000), t(9, 16)).await);
    invalide(ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("706100", -1), t(9, 16)).await);
    invalide(ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("999999", 1), t(9, 16)).await);
    // Un budget sans ligne ne se propose pas.
    invalide(ent.cg_budget_proposer_a(c.etab, c.sec, SEC, v1.id, t(9, 16)).await);
    ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("706100", 16_000), t(9, 16)).await.unwrap();
    ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("606100", 100_000), t(9, 16)).await.unwrap();
    // Écraser un montant ne crée pas de doublon ; 0 retire la ligne.
    ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("706100", 17_000), t(9, 16)).await.unwrap();
    ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("706100", 16_000), t(9, 16)).await.unwrap();
    let det = ent.cg_budget_detail_a(c.etab, c.sec, SEC, v1.id).await.unwrap();
    assert_eq!(det.lignes.len(), 2);
    assert_eq!((det.budget.total_charges_centimes, det.budget.total_produits_centimes), (100_000, 16_000));

    // Proposé : lignes figées ; renvoyé en brouillon, elles se rouvrent.
    ent.cg_budget_proposer_a(c.etab, c.sec, SEC, v1.id, t(9, 17)).await.unwrap();
    en_conflit(ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("706100", 1), t(9, 17)).await);
    en_conflit(ent.cg_budget_supprimer_a(c.etab, c.sec, SEC, v1.id, t(9, 17)).await);
    ent.cg_budget_renvoyer_a(c.etab, c.sec, SEC, v1.id, t(9, 17)).await.unwrap();
    ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("606100", 120_000), t(9, 17)).await.unwrap();
    // Un brouillon ne se vote pas ; le vote exige le droit, une instance et une date passée.
    let vote = VoterBudgetBody { date_vote: d(2026, 12, 9), instance: "Conseil d'administration".into(), deliberation_ref: Some("CA-2026-12".into()) };
    en_conflit(ent.cg_budget_voter_a(c.etab, c.compta, COMPTA, v1.id, &vote, t(9, 18)).await);
    ent.cg_budget_proposer_a(c.etab, c.sec, SEC, v1.id, t(9, 18)).await.unwrap();
    assert!(matches!(ent.cg_budget_voter_a(c.etab, c.sec, SEC, v1.id, &vote, t(9, 18)).await, Err(EntDbError::Forbidden)));
    invalide(ent.cg_budget_voter_a(c.etab, c.compta, COMPTA, v1.id, &VoterBudgetBody { date_vote: d(2026, 12, 20), ..vote.clone() }, t(9, 18)).await);
    invalide(ent.cg_budget_voter_a(c.etab, c.compta, COMPTA, v1.id, &VoterBudgetBody { instance: "  ".into(), ..vote.clone() }, t(9, 18)).await);
    let v = ent.cg_budget_voter_a(c.etab, c.compta, COMPTA, v1.id, &vote, t(9, 18)).await.unwrap();
    assert_eq!((v.etat.as_str(), v.date_vote), ("vote", Some(d(2026, 12, 9))));
    // Version votée figée, y compris contre le SQL direct (garde de base).
    en_conflit(ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("706100", 1), t(9, 19)).await);
    assert!(sqlx::query("UPDATE ent_cg_budget_ligne SET montant_centimes = 1 WHERE etablissement_id = $1 AND budget_id = $2")
        .bind(c.etab)
        .bind(v1.id)
        .execute(ent.pool_verif())
        .await
        .is_err());

    // Suivi : 706100 voté 160 €, réalisé 145,50 € = 90 % : alerte à 80 % ; 606100 voté et non réalisé.
    let suivi = ent.cg_budget_suivi_a(c.etab, c.sec, SEC, c.exercice).await.unwrap();
    assert_eq!(suivi.budget.as_ref().map(|x| x.version), Some(1));
    let l = suivi.lignes.iter().find(|l| l.compte_numero == "706100").unwrap();
    assert_eq!((l.vote_centimes, l.realise_centimes, l.disponible_centimes), (16_000, 14_550, 1_450));
    assert_eq!((l.taux_pour_cent, l.niveau.as_str()), (Some(90), "alerte_80"));
    let l = suivi.lignes.iter().find(|l| l.compte_numero == "606100").unwrap();
    assert_eq!((l.realise_centimes, l.niveau.as_str()), (0, "ok"));
    // Le rabais (709000) n'a pas de ligne votée : réalisé négatif, jamais « hors budget ».
    assert!(suivi.lignes.iter().any(|l| l.compte_numero == "709000" && l.realise_centimes == -1_000));

    // Décision modificative : copie de la version votée, une seule à la fois, l'ancienne reste le budget courant.
    let v2 = ent.cg_creer_budget_a(c.etab, c.sec, SEC, &CreerBudgetBody { libelle: "DM 1".into(), ..corps.clone() }, t(9, 20)).await.unwrap();
    assert_eq!((v2.version, v2.nature.as_str(), v2.total_charges_centimes), (2, "rectificatif", 120_000));
    en_conflit(ent.cg_creer_budget_a(c.etab, c.sec, SEC, &corps, t(9, 20)).await);
    assert_eq!(ent.cg_budget_suivi_a(c.etab, c.sec, SEC, c.exercice).await.unwrap().budget.map(|x| x.version), Some(1));
    ent.cg_budget_supprimer_a(c.etab, c.sec, SEC, v2.id, t(9, 20)).await.unwrap();
    assert_eq!(ent.cg_budgets_a(c.etab, c.sec, SEC, c.exercice).await.unwrap().len(), 1);
    // Journal des gestes en ajout seul.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action LIKE 'budget\\_%'")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(n >= 12, "{n}");
}
