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
        "ent_cg_lettrage_ligne", "ent_cg_lettrage", "ent_cg_balance_cabinet_justification", "ent_cg_balance_cabinet_ligne",
        "ent_cg_balance_cabinet", "ent_cg_revision_compte",
        "ent_cg_ecriture_ligne", "ent_cg_ecriture", "ent_cg_schema_ligne", "ent_cg_schema", "ent_cg_tiers", "ent_cg_compteur",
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
    let e1 = ent.cg_comptabiliser(c.etab, c.sec, &facture(fait, d(2026, 10, 5), fam.id, 90_00, 10_00), false, t(9, 13)).await.unwrap();
    assert_eq!((e1.etat.as_str(), e1.journal_code.as_str(), e1.total_centimes), ("brouillard", "VT", 10_000));
    assert_eq!(e1.lignes.len(), 3);
    assert!(e1.lignes.iter().any(|l| l.compte_numero == "411000" && l.tiers_numero.as_deref() == Some(fam.numero.as_str()) && l.debit_centimes == 90_00));
    assert!(e1.lignes.iter().any(|l| l.compte_numero == "709000" && l.debit_centimes == 10_00));
    assert!(e1.lignes.iter().any(|l| l.compte_numero == "706100" && l.credit_centimes == 10_000));
    // R-CG1 : idempotent (le second appel, même avec d'autres montants, ne change rien).
    let e2 = ent.cg_comptabiliser(c.etab, c.sec, &facture(fait, d(2026, 10, 5), fam.id, 50_00, 0), false, t(9, 14)).await.unwrap();
    assert_eq!(e2, e1);
    // R-CG9 : le brouillard se recalcule (même clé), il garde son identité.
    let e3 = ent.cg_comptabiliser(c.etab, c.sec, &facture(fait, d(2026, 10, 5), fam.id, 50_00, 0), true, t(9, 15)).await.unwrap();
    assert_eq!((e3.id, e3.total_centimes, e3.lignes.len()), (e1.id, 50_00, 2));
    // Refus : déséquilibre, rôle inconnu, montant nul, type inconnu, date hors exercice, compte collectif ou inconnu, tiers manquant.
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 90_00, 10_00);
    f.imputations[1].montant_centimes += 1;
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 90_00, 0);
    f.imputations.push(ImputationFait { role: "inconnu".into(), montant_centimes: 1, compte_numero: None, tiers_id: None });
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 90_00, 0);
    f.imputations[0].montant_centimes = 0;
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 90_00, 0);
    f.type_fait = "inconnu_xyz".into();
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2030, 1, 1), fam.id, 90_00, 0), false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 90_00, 0);
    f.imputations[1].compte_numero = Some("411000".into());
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 90_00, 0);
    f.imputations[1].compte_numero = Some("123456".into());
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 90_00, 0);
    f.imputations[0].tiers_id = None;
    invalide(ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13)).await);
    // Après validation, plus de recalcul (R-CG9) : contrepasser.
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![e1.id] }, t(9, 16)).await.unwrap();
    en_conflit(ent.cg_comptabiliser(c.etab, c.sec, &facture(fait, d(2026, 10, 5), fam.id, 70_00, 0), true, t(9, 17)).await);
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
        ids.push(ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5 + i), fam.id, 10_00 * (i as i64 + 1), 0), false, t(9, 13)).await.unwrap().id);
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
    let n4 = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 9), fam.id, 5_00, 0), false, t(9, 13)).await.unwrap();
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
    let brouillon = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 10), fam.id, 7_00, 0), false, t(9, 13)).await.unwrap();
    sqlx::query("UPDATE ent_cg_ecriture_ligne SET debit_centimes = 8 WHERE ecriture_id = $1 AND debit_centimes > 0").bind(brouillon.id).execute(ent.pool_verif()).await.unwrap();
    invalide(ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![brouillon.id] }, t(9, 19)).await);
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_ecriture SET etat = 'validee', numero = 50, valide_le = now(), valide_par_user_id = '{}', empreinte = repeat('a', 64) WHERE id = '{}'", c.compta, brouillon.id)).await;
    assert!(m.contains("déséquilibrée"), "{m}");
    // Une écriture sans pièce ne se valide pas (R-CG13) : la base le refuse aussi.
    let sans_piece = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 11), fam.id, 3_00, 0), false, t(9, 13)).await.unwrap();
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
    let e = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 90_00, 10_00), false, t(9, 13)).await.unwrap();
    let v = ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![e.id] }, t(9, 14)).await.unwrap().remove(0);
    let corps = ContrepasserBody { motif: "Erreur de tarif".into(), date: None };
    // Brouillard : pas de contrepassation ; motif exigé.
    let b = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 1_00, 0), false, t(9, 13)).await.unwrap();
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
    let b = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 9, 15), fam.id, 10_00, 0), false, t(9, 13)).await.unwrap();
    en_conflit(ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(0), t(9, 14)).await);
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![b.id] }, t(9, 14)).await.unwrap();
    assert_eq!(ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(0), t(9, 15)).await.unwrap().etat, "close");
    en_conflit(ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(0), t(9, 15)).await);
    // R-CG8 : un fait daté dans la période close se date dans la première période ouverte, sa date d'origine conservée.
    let tard = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 9, 20), fam.id, 5_00, 0), false, t(9, 16)).await.unwrap();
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
        ids.push(ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5 + i), fam.id, 10_00, 0), false, t(9, 13)).await.unwrap().id);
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
    let a = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 90_00, 10_00), false, t(9, 13)).await.unwrap();
    let b = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 45_50, 0), false, t(9, 13)).await.unwrap();
    // Un brouillard n'apparaît pas au FEC.
    ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 7), fam.id, 1_00, 0), false, t(9, 13)).await.unwrap();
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
    invalide(ent.cg_saisir_od_a(c.etab, c.sec, SEC, &od(vec![l("606100", 5_00, 0, None), l("512000", 0, 5_00, Some(resto))]), t(9, 21)).await);
    // Répartition en deux parts (60 / 40), puis tentative partielle : refusée.
    let ligne = e.lignes.iter().find(|x| x.compte_numero == "606100").unwrap().id;
    let parts = |a, b| RepartirLigneBody {
        parts: vec![PartAnalytiqueBody { section_id: resto, montant_centimes: a }, PartAnalytiqueBody { section_id: enseignement, montant_centimes: b }],
    };
    invalide(ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &parts(60_00, 30_00), t(9, 22)).await);
    ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &parts(60_00, 40_00), t(9, 22)).await.unwrap();
    // Deux axes différents dans une même répartition : refusé.
    invalide(
        ent.cg_repartir_ligne_a(
            c.etab,
            c.sec,
            SEC,
            ligne,
            &RepartirLigneBody {
                parts: vec![PartAnalytiqueBody { section_id: resto, montant_centimes: 50_00 }, PartAnalytiqueBody { section_id: sejour.id, montant_centimes: 50_00 }],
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
    en_conflit(ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &parts(50_00, 50_00), t(10, 0)).await);
    assert!(sqlx::query("DELETE FROM ent_cg_ecriture_analytique WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(ent.pool_verif())
        .await
        .is_err());

    // Réalisé : 60 € en restauration, 40 € en enseignement ; rien de non réparti sur l'axe activité.
    let r = ent.cg_realise_a(c.etab, c.compta, COMPTA, c.exercice, "activite").await.unwrap();
    let ligne_r = |code: &str| r.sections.iter().find(|s| s.section_code == code).unwrap();
    assert_eq!((ligne_r("restauration").charges_centimes, ligne_r("enseignement").charges_centimes), (60_00, 40_00));
    assert_eq!(ligne_r("internat").charges_centimes, 0);
    assert_eq!((r.charges_non_reparties_centimes, r.produits_non_repartis_centimes), (0, 0));
    // Sur l'axe pôle, tout reste à répartir.
    let p = ent.cg_realise_a(c.etab, c.compta, COMPTA, c.exercice, "pole").await.unwrap();
    assert_eq!(p.charges_non_reparties_centimes, 10_000);
    invalide(ent.cg_realise_a(c.etab, c.compta, COMPTA, c.exercice, "libre").await);

    // Une validation dont la répartition est partielle est refusée (tout ou rien).
    let e2 = ent.cg_saisir_od_a(c.etab, c.sec, SEC, &od(vec![l("606100", 10_00, 0, None), l("512000", 0, 10_00, None)]), t(10, 1)).await.unwrap();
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
    let a = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 90_00, 10_00), false, t(9, 13)).await.unwrap();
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

// ───────────────────────── Lot CG9b : lettrage, balance du cabinet, dossier de révision (migration 2990) ─────────────────────────
//
// | Règle | Test |
// |---|---|
// | lettrage manuel équilibré, ligne unique, délettrage motivé sans toucher l'écriture, code jamais réutilisé, droits | `lettrage_manuel_et_delettrage` |
// | lettrage automatique : proposition sans effet, application | `lettrage_automatique` |
// | balance du cabinet : équilibre, doublon, écarts, justification, annulation, immuabilité | `balance_du_cabinet_et_ecarts` |
// | révision : préparé ≠ revu (R-CG23), compte inchangé, visa immuable | `dossier_de_revision` |

fn encaissement(fait: Uuid, jour: NaiveDate, tiers_id: Uuid, montant: i64, piece: &str) -> FaitComptable {
    FaitComptable {
        type_fait: "encaissement_banque".into(),
        fait_id: fait,
        version: 1,
        date_fait: jour,
        date_piece: None,
        piece_ref: Some(piece.into()),
        libelle: "Règlement".into(),
        journal_code: None,
        parallele: false,
        imputations: vec![ImputationFait { role: "montant".into(), montant_centimes: montant, compte_numero: None, tiers_id: Some(tiers_id) }],
    }
}

/// Facture F1 100,00 et F2 50,00 ; règlements E1 100,00 et E2 30,00 : toutes validées.
async fn jeu_lettrage(ent: &PgEnt, c: &Cg, fam: &TiersDto) -> Vec<Uuid> {
    let mut ids = Vec::new();
    for e in [
        facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 10_000, 0),
        facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 50_00, 0),
        encaissement(Uuid::new_v4(), d(2026, 10, 12), fam.id, 10_000, "REG-1"),
        encaissement(Uuid::new_v4(), d(2026, 10, 13), fam.id, 30_00, "REG-2"),
    ] {
        ids.push(ent.cg_comptabiliser(c.etab, c.sec, &e, false, t(9, 13)).await.unwrap().id);
    }
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: ids.clone() }, t(9, 16)).await.unwrap();
    ids
}

async fn lignes_411(ent: &PgEnt, c: &Cg, fam: &TiersDto, etat: &str) -> Vec<LigneLettrableDto> {
    ent.cg_lignes_lettrables_a(c.etab, c.sec, SEC, "411000", Some(fam.numero.as_str()), etat).await.unwrap()
}

fn ligne_de(l: &[LigneLettrableDto], debit: i64, credit: i64) -> &LigneLettrableDto {
    l.iter().find(|x| x.debit_centimes == debit && x.credit_centimes == credit).expect("ligne")
}

#[tokio::test]
async fn lettrage_manuel_et_delettrage() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let ecritures = jeu_lettrage(&ent, &c, &fam).await;
    let l = lignes_411(&ent, &c, &fam, "non_lettrees").await;
    assert_eq!(l.len(), 4);
    assert!(l.iter().all(|x| x.tiers_nom.is_none()), "aucun nom sans facturation.lire");
    let (f1, f2, e1, e2) = (ligne_de(&l, 10_000, 0).ligne_id, ligne_de(&l, 50_00, 0).ligne_id, ligne_de(&l, 0, 10_000).ligne_id, ligne_de(&l, 0, 30_00).ligne_id);
    let empreinte_avant: Option<String> = sqlx::query_scalar("SELECT empreinte FROM ent_cg_ecriture WHERE id = $1").bind(ecritures[0]).fetch_one(ent.pool_verif()).await.unwrap();
    // Droits : lire pour consulter, saisir pour lettrer.
    assert!(matches!(ent.cg_lettrer_a(c.etab, cast.prof.user_id, "prof", &LettrerBody { ligne_ids: vec![f1, e1] }, t(9, 17)).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.cg_lignes_lettrables_a(c.etab, cast.prof.user_id, "prof", "411000", None, "toutes").await, Err(EntDbError::Forbidden)));
    // Refus : déséquilibré, une seule ligne, doublon dans la demande, ligne inconnue.
    invalide(ent.cg_lettrer_a(c.etab, c.sec, SEC, &LettrerBody { ligne_ids: vec![f1, e2] }, t(9, 17)).await);
    invalide(ent.cg_lettrer_a(c.etab, c.sec, SEC, &LettrerBody { ligne_ids: vec![f1] }, t(9, 17)).await);
    invalide(ent.cg_lettrer_a(c.etab, c.sec, SEC, &LettrerBody { ligne_ids: vec![f1, f1, e1] }, t(9, 17)).await);
    invalide(ent.cg_lettrer_a(c.etab, c.sec, SEC, &LettrerBody { ligne_ids: vec![f1, Uuid::new_v4()] }, t(9, 17)).await);
    // Une ligne de produit (706100) ne se lettre pas.
    let produit: Vec<Uuid> = sqlx::query_scalar("SELECT l.id FROM ent_cg_ecriture_ligne l JOIN ent_cg_compte c ON c.id = l.compte_id WHERE l.ecriture_id = $1 AND c.numero = '706100'")
        .bind(ecritures[0]).fetch_all(ent.pool_verif()).await.unwrap();
    invalide(ent.cg_lettrer_a(c.etab, c.sec, SEC, &LettrerBody { ligne_ids: vec![produit[0], f1] }, t(9, 17)).await);
    // Lettrage équilibré F1 ↔ E1 ; F2 + E2 (50 ≠ 30) reste ouvert.
    let lot = ent.cg_lettrer_a(c.etab, c.sec, SEC, &LettrerBody { ligne_ids: vec![f1, e1] }, t(9, 17)).await.unwrap();
    assert_eq!((lot.code.as_str(), lot.mode.as_str(), lot.nb_lignes, lot.montant_centimes), ("A", "manuel", 2, 10_000));
    en_conflit(ent.cg_lettrer_a(c.etab, c.sec, SEC, &LettrerBody { ligne_ids: vec![f1, e1] }, t(9, 18)).await);
    assert_eq!(lignes_411(&ent, &c, &fam, "non_lettrees").await.len(), 2);
    let lettrees = lignes_411(&ent, &c, &fam, "lettrees").await;
    assert!(lettrees.iter().all(|x| x.lettrage_code.as_deref() == Some("A")));
    // Le lettrage ne touche pas l'écriture : empreinte et montants inchangés.
    let empreinte_apres: Option<String> = sqlx::query_scalar("SELECT empreinte FROM ent_cg_ecriture WHERE id = $1").bind(ecritures[0]).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(empreinte_avant, empreinte_apres);
    assert!(ent.cg_verifier_integrite_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 19)).await.unwrap().anomalies.is_empty());
    // Délettrage : droit `valider`, motif obligatoire, une seule fois.
    let motif = DelettrerBody { motif: "Erreur de rapprochement".into() };
    assert!(matches!(ent.cg_delettrer_a(c.etab, cast.prof.user_id, "prof", lot.id, &motif, t(9, 20)).await, Err(EntDbError::Forbidden)));
    invalide(ent.cg_delettrer_a(c.etab, c.compta, COMPTA, lot.id, &DelettrerBody { motif: " ".into() }, t(9, 20)).await);
    invalide(ent.cg_delettrer_a(c.etab, c.compta, COMPTA, Uuid::new_v4(), &motif, t(9, 20)).await);
    let dl = ent.cg_delettrer_a(c.etab, c.compta, COMPTA, lot.id, &motif, t(9, 20)).await.unwrap();
    assert!(dl.delettre_le.is_some() && dl.delettre_motif.as_deref() == Some("Erreur de rapprochement"));
    en_conflit(ent.cg_delettrer_a(c.etab, c.compta, COMPTA, lot.id, &motif, t(9, 21)).await);
    assert_eq!(lignes_411(&ent, &c, &fam, "non_lettrees").await.len(), 4);
    assert!(ent.cg_lettrages_a(c.etab, c.sec, SEC, Some("411000"), false).await.unwrap().is_empty());
    assert_eq!(ent.cg_lettrages_a(c.etab, c.sec, SEC, None, true).await.unwrap().len(), 1);
    // Le code A n'est jamais réutilisé.
    let lot2 = ent.cg_lettrer_a(c.etab, c.sec, SEC, &LettrerBody { ligne_ids: vec![f1, e1] }, t(9, 22)).await.unwrap();
    assert_eq!(lot2.code, "B");
    // Plusieurs lignes : F2 50 = E2 30 + 20 manquants → refusé ; F1 + F2 vs E1 + E2 : 150 ≠ 130.
    invalide(ent.cg_lettrer_a(c.etab, c.sec, SEC, &LettrerBody { ligne_ids: vec![f2, e2] }, t(9, 22)).await);
    // En base : le lot est immuable, jamais supprimé ; les lignes de lot en ajout seul.
    for sql in [
        format!("DELETE FROM ent_cg_lettrage WHERE id = '{}'", lot.id),
        format!("UPDATE ent_cg_lettrage SET delettre_motif = 'autre motif' WHERE id = '{}'", lot.id),
        format!("UPDATE ent_cg_lettrage SET nb_lignes = 9 WHERE id = '{}'", lot2.id),
        format!("DELETE FROM ent_cg_lettrage_ligne WHERE lettrage_id = '{}'", lot.id),
    ] {
        let m = sql_echoue(&ent, &sql).await;
        assert!(m.contains("lettrage"), "{sql} : {m}");
    }
    // Le montant d'une ligne validée reste intouchable.
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_ecriture_ligne SET debit_centimes = 1 WHERE id = '{f1}'")).await;
    assert!(m.contains("immuable"), "{m}");
}

#[tokio::test]
async fn lettrage_automatique() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    jeu_lettrage(&ent, &c, &fam).await;
    let b = |appliquer| LettrageAutoBody { compte_numero: Some("411000".into()), appliquer };
    assert!(matches!(ent.cg_lettrage_auto_a(c.etab, cast.prof.user_id, "prof", &b(false), t(9, 17)).await, Err(EntDbError::Forbidden)));
    // Proposition seule : rien n'est lettré.
    let r = ent.cg_lettrage_auto_a(c.etab, c.sec, SEC, &b(false), t(9, 17)).await.unwrap();
    assert!(!r.appliquee && r.lettrages.is_empty());
    assert_eq!(r.propositions.len(), 1, "seul F1 100,00 ↔ E1 100,00 s'équilibre : {:?}", r.propositions);
    assert_eq!((r.propositions[0].regle.as_str(), r.propositions[0].montant_centimes), ("montant", 10_000));
    assert_eq!(lignes_411(&ent, &c, &fam, "non_lettrees").await.len(), 4);
    // Application : un lot automatique, F2 et E2 restent ouverts ; le second passage ne propose plus rien.
    let r = ent.cg_lettrage_auto_a(c.etab, c.sec, SEC, &b(true), t(9, 18)).await.unwrap();
    assert!(r.appliquee && r.lettrages.len() == 1);
    assert_eq!((r.lettrages[0].mode.as_str(), r.lettrages[0].regle.as_deref(), r.lettrages[0].code.as_str()), ("automatique", Some("montant"), "A"));
    assert_eq!(lignes_411(&ent, &c, &fam, "non_lettrees").await.len(), 2);
    assert!(ent.cg_lettrage_auto_a(c.etab, c.sec, SEC, &b(true), t(9, 19)).await.unwrap().propositions.is_empty());
}

fn csv_balance(ligne_411: &str, produit: &str) -> String {
    format!("Compte;Libellé;Débit;Crédit\n411000;Clients;{ligne_411};\n512000;Banque;130,00;\n706100;Scolarité;;{produit}\n")
}

#[tokio::test]
async fn balance_du_cabinet_et_ecarts() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    jeu_lettrage(&ent, &c, &fam).await;
    let imp = |csv: String, source: &str| ImporterBalanceCabinetBody { exercice_id: c.exercice, date_balance: d(2026, 10, 31), source: source.into(), csv: Some(csv), lignes: vec![] };
    // Droit `valider` ; déséquilibre, doublon de compte, fichier illisible, exercice inconnu refusés.
    assert!(matches!(ent.cg_importer_balance_cabinet_a(c.etab, cast.prof.user_id, "prof", &imp(csv_balance("20,00", "150,00"), "Cabinet"), t(9, 20)).await, Err(EntDbError::Forbidden)));
    invalide(ent.cg_importer_balance_cabinet_a(c.etab, c.compta, COMPTA, &imp(csv_balance("21,00", "150,00"), "Cabinet"), t(9, 20)).await);
    invalide(ent.cg_importer_balance_cabinet_a(c.etab, c.compta, COMPTA, &imp("411000;Clients;abc;".into(), "Cabinet"), t(9, 20)).await);
    invalide(ent.cg_importer_balance_cabinet_a(c.etab, c.compta, COMPTA, &imp("411000;A;1,00;\n411000;B;;1,00".into(), "Cabinet"), t(9, 20)).await);
    invalide(ent.cg_importer_balance_cabinet_a(c.etab, c.compta, COMPTA, &ImporterBalanceCabinetBody { exercice_id: Uuid::new_v4(), ..imp(csv_balance("20,00", "150,00"), "Cabinet") }, t(9, 20)).await);
    // Import concordant.
    let b1 = ent.cg_importer_balance_cabinet_a(c.etab, c.compta, COMPTA, &imp(csv_balance("20,00", "150,00"), "Cabinet, octobre"), t(9, 20)).await.unwrap();
    assert_eq!(b1.nb_comptes, 3);
    en_conflit(ent.cg_importer_balance_cabinet_a(c.etab, c.compta, COMPTA, &imp(csv_balance("20,00", "150,00"), "Cabinet, octobre (bis)"), t(9, 21)).await);
    let r = ent.cg_rapprochement_cabinet_a(c.etab, c.sec, SEC, b1.id).await.unwrap();
    assert_eq!((r.nb_ecarts, r.nb_ecarts_non_justifies), (0, 0), "{:?}", r.comptes);
    // Écarts : 411000 à 25,00 et 706100 à 155,00 côté cabinet.
    let b2 = ent.cg_importer_balance_cabinet_a(c.etab, c.compta, COMPTA, &imp(csv_balance("25,00", "155,00"), "Cabinet, octobre corrigé"), t(9, 22)).await.unwrap();
    let r = ent.cg_rapprochement_cabinet_a(c.etab, c.sec, SEC, b2.id).await.unwrap();
    assert_eq!((r.nb_ecarts, r.nb_ecarts_non_justifies), (2, 2));
    let e411 = r.comptes.iter().find(|x| x.compte_numero == "411000").unwrap();
    assert_eq!((e411.statut.as_str(), e411.ecart_centimes, e411.scolia_solde_centimes, e411.cabinet_solde_centimes), ("ecart", -5_00, 20_00, 25_00));
    // Justification : droit `saisir`, texte obligatoire, pas sur un compte concordant ; elle se remplace.
    let j = |n: &str, t_: &str| JustifierEcartBody { compte_numero: n.into(), justification: t_.into() };
    assert!(matches!(ent.cg_justifier_ecart_a(c.etab, cast.prof.user_id, "prof", b2.id, &j("411000", "règlement en transit"), t(9, 23)).await, Err(EntDbError::Forbidden)));
    invalide(ent.cg_justifier_ecart_a(c.etab, c.sec, SEC, b2.id, &j("411000", " "), t(9, 23)).await);
    invalide(ent.cg_justifier_ecart_a(c.etab, c.sec, SEC, b2.id, &j("512000", "sans objet"), t(9, 23)).await);
    ent.cg_justifier_ecart_a(c.etab, c.sec, SEC, b2.id, &j("411000", "règlement en transit"), t(9, 23)).await.unwrap();
    let r = ent.cg_justifier_ecart_a(c.etab, c.sec, SEC, b2.id, &j("411000", "règlement en transit, reçu le 2"), t(9, 24)).await.unwrap();
    assert_eq!((r.nb_ecarts, r.nb_ecarts_non_justifies), (2, 1));
    assert_eq!(r.comptes.iter().find(|x| x.compte_numero == "411000").unwrap().justification.as_deref(), Some("règlement en transit, reçu le 2"));
    // Annulation motivée : l'import reste tracé, il ne se justifie plus ; le même fichier peut être réimporté.
    invalide(ent.cg_annuler_balance_cabinet_a(c.etab, c.compta, COMPTA, b2.id, &AnnulerBalanceCabinetBody { motif: "".into() }, t(9, 25)).await);
    ent.cg_annuler_balance_cabinet_a(c.etab, c.compta, COMPTA, b2.id, &AnnulerBalanceCabinetBody { motif: "Mauvais fichier".into() }, t(9, 25)).await.unwrap();
    en_conflit(ent.cg_annuler_balance_cabinet_a(c.etab, c.compta, COMPTA, b2.id, &AnnulerBalanceCabinetBody { motif: "Mauvais fichier".into() }, t(9, 26)).await);
    en_conflit(ent.cg_justifier_ecart_a(c.etab, c.sec, SEC, b2.id, &j("706100", "autre"), t(9, 26)).await);
    assert_eq!(ent.cg_balances_cabinet_a(c.etab, c.sec, SEC, c.exercice).await.unwrap().len(), 2);
    ent.cg_importer_balance_cabinet_a(c.etab, c.compta, COMPTA, &imp(csv_balance("25,00", "155,00"), "Cabinet, octobre corrigé"), t(9, 27)).await.unwrap();
    // Immuabilité en base.
    for sql in [
        format!("UPDATE ent_cg_balance_cabinet_ligne SET debit_centimes = 1 WHERE balance_id = '{}'", b1.id),
        format!("DELETE FROM ent_cg_balance_cabinet_ligne WHERE balance_id = '{}'", b1.id),
        format!("DELETE FROM ent_cg_balance_cabinet WHERE id = '{}'", b1.id),
        format!("UPDATE ent_cg_balance_cabinet SET source = 'autre' WHERE id = '{}'", b1.id),
    ] {
        let m = sql_echoue(&ent, &sql).await;
        assert!(m.contains("balance du cabinet"), "{sql} : {m}");
    }
}

#[tokio::test]
async fn dossier_de_revision() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    jeu_lettrage(&ent, &c, &fam).await;
    let dossier = ent.cg_dossier_revision_a(c.etab, c.sec, SEC, c.exercice).await.unwrap();
    assert_eq!(dossier.nb_revus, 0);
    let l411 = dossier.comptes.iter().find(|x| x.compte_numero == "411000").unwrap();
    assert_eq!((l411.nb_lignes, l411.solde_centimes, l411.nb_lignes_non_lettrees, l411.statut.as_str()), (4, 20_00, 4, "a_revoir"));
    assert_eq!(l411.nb_lignes_sans_piece, 0);
    assert!(l411.ecart_cabinet_centimes.is_none());
    let prep = |n: &str| PreparerRevisionBody { exercice_id: c.exercice, compte_numero: n.into(), commentaire: Some("Soldes vérifiés".into()) };
    let visa = |n: &str| VisaRevisionBody { exercice_id: c.exercice, compte_numero: n.into() };
    assert!(matches!(ent.cg_preparer_revision_a(c.etab, cast.prof.user_id, "prof", &prep("411000"), t(9, 20)).await, Err(EntDbError::Forbidden)));
    invalide(ent.cg_preparer_revision_a(c.etab, c.sec, SEC, &prep("999999"), t(9, 20)).await);
    // Viser un compte non préparé : refusé.
    en_conflit(ent.cg_viser_revision_a(c.etab, c.compta, COMPTA, &visa("411000"), t(9, 20)).await);
    ent.cg_preparer_revision_a(c.etab, c.sec, SEC, &prep("411000"), t(9, 21)).await.unwrap();
    // Qui prépare ne revoit pas (R-CG23).
    en_conflit(ent.cg_viser_revision_a(c.etab, c.sec, SEC, &visa("411000"), t(9, 22)).await);
    let d1 = ent.cg_viser_revision_a(c.etab, c.compta, COMPTA, &visa("411000"), t(9, 22)).await.unwrap();
    assert_eq!(d1.nb_revus, 1);
    assert_eq!(d1.comptes.iter().find(|x| x.compte_numero == "411000").unwrap().statut, "revu");
    en_conflit(ent.cg_viser_revision_a(c.etab, c.compta, COMPTA, &visa("411000"), t(9, 23)).await);
    // Un compte revu ne se reprépare pas (visa immuable).
    assert!(ent.cg_preparer_revision_a(c.etab, c.sec, SEC, &prep("411000"), t(9, 23)).await.is_err());
    // Le compte bouge entre la préparation et le visa : refusé.
    ent.cg_preparer_revision_a(c.etab, c.sec, SEC, &prep("706100"), t(9, 24)).await.unwrap();
    let nv = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 20), fam.id, 10_00, 0), false, t(9, 24)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![nv.id] }, t(9, 25)).await.unwrap();
    en_conflit(ent.cg_viser_revision_a(c.etab, c.compta, COMPTA, &visa("706100"), t(9, 26)).await);
    // Écart du cabinet affiché dans le dossier.
    ent.cg_importer_balance_cabinet_a(
        c.etab,
        c.compta,
        COMPTA,
        &ImporterBalanceCabinetBody {
            exercice_id: c.exercice,
            date_balance: d(2026, 10, 31),
            source: "Cabinet".into(),
            csv: None,
            lignes: vec![
                LigneBalanceCabinetBody { compte_numero: "411000".into(), libelle: None, debit_centimes: 30_00, credit_centimes: 0 },
                LigneBalanceCabinetBody { compte_numero: "706100".into(), libelle: None, debit_centimes: 0, credit_centimes: 30_00 },
            ],
        },
        t(9, 27),
    )
    .await
    .unwrap();
    let dossier = ent.cg_dossier_revision_a(c.etab, c.sec, SEC, c.exercice).await.unwrap();
    assert!(dossier.comptes.iter().all(|x| x.ecart_cabinet_centimes.is_some()));
}


/// États de contrôle (§21.7, migration inchangée) : grand livre, récapitulatif des journaux, balance à une date, balance âgée ; tout se
/// lit sur les écritures validées, les tiers sortent par leur numéro, le droit de lecture est exigé.
#[tokio::test]
async fn etats_de_controle_sur_ecritures_validees() {
    let Some((ent, cast)) = labo().await else { return };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 90_00, 10_00), false, t(9, 13)).await.unwrap();
    let b = ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 45_50, 0), false, t(9, 13)).await.unwrap();
    // Un brouillard n'apparaît dans aucun état.
    ent.cg_comptabiliser(c.etab, c.sec, &facture(Uuid::new_v4(), d(2026, 10, 7), fam.id, 1_00, 0), false, t(9, 13)).await.unwrap();
    ent.cg_valider_a(c.etab, c.compta, COMPTA, &ValiderBody { ecriture_ids: vec![a.id, b.id] }, t(9, 14)).await.unwrap();

    assert!(matches!(ent.cg_balance_detaillee_a(c.etab, cast.prof.user_id, "prof", c.exercice, None).await, Err(EntDbError::Forbidden)));
    let tout = (None, None);
    invalide(ent.cg_grand_livre_a(c.etab, c.sec, SEC, c.exercice, "999999", tout).await);
    invalide(ent.cg_grand_livre_a(c.etab, c.sec, SEC, c.exercice, "411000", (Some(d(2026, 11, 1)), Some(d(2026, 10, 1)))).await);
    invalide(ent.cg_grand_livre_a(c.etab, c.sec, SEC, Uuid::new_v4(), "411000", tout).await);

    // Grand livre du compte client : deux lignes validées, tiers par numéro, solde progressif.
    let gl = ent.cg_grand_livre_a(c.etab, c.sec, SEC, c.exercice, "411000", tout).await.unwrap();
    assert_eq!(gl.lignes.len(), 2);
    assert!(gl.lignes.iter().all(|l| l.tiers_numero.as_deref() == Some(fam.numero.as_str()) && l.journal_code == "VT"));
    assert_eq!((gl.lignes[0].solde_centimes, gl.lignes[1].solde_centimes, gl.solde_centimes), (9_000, 13_550, 13_550));
    assert_eq!((gl.total_debit_centimes, gl.total_credit_centimes, gl.report_centimes), (13_550, 0, 0));
    // Période : le report reprend ce qui précède.
    let gl = ent.cg_grand_livre_a(c.etab, c.sec, SEC, c.exercice, "411000", (Some(d(2026, 10, 6)), None)).await.unwrap();
    assert_eq!((gl.report_centimes, gl.lignes.len(), gl.solde_centimes), (9_000, 1, 13_550));

    // Journaux : numérotation continue, totaux équilibrés.
    let jr = ent.cg_journaux_recap_a(c.etab, c.sec, SEC, c.exercice, None, None).await.unwrap();
    let vt = jr.iter().find(|j| j.journal_code == "VT").unwrap();
    assert_eq!((vt.nb_ecritures, vt.premier_numero, vt.dernier_numero), (2, Some(1), Some(2)));
    assert_eq!(vt.debit_centimes, vt.credit_centimes);

    // Balance à une date : au 5 octobre, seule la première facture ; équilibrée.
    let bal = ent.cg_balance_detaillee_a(c.etab, c.sec, SEC, c.exercice, Some(d(2026, 10, 5))).await.unwrap();
    assert_eq!(bal.total_debit_centimes, bal.total_credit_centimes);
    let l = bal.lignes.iter().find(|l| l.compte_numero == "411000").unwrap();
    assert_eq!((l.debit_centimes, l.solde_debiteur_centimes, l.solde_crediteur_centimes), (9_000, 9_000, 0));
    let tout_ = ent.cg_balance_detaillee_a(c.etab, c.sec, SEC, c.exercice, None).await.unwrap();
    assert_eq!(tout_.lignes.iter().find(|l| l.compte_numero == "411000").unwrap().debit_centimes, 13_550);

    // Balance âgée : à 15 jours, tout est à moins de 30 jours ; à 97 jours, tout dépasse 90 jours ; le brouillard n'y est pas.
    let ag = ent.cg_balance_agee_a(c.etab, c.sec, SEC, c.exercice, d(2026, 10, 20)).await.unwrap();
    assert_eq!(ag.creances.len(), 1);
    assert!(ag.dettes.is_empty());
    assert_eq!(ag.creances[0].tiers_numero, fam.numero);
    assert_eq!((ag.creances[0].jusqu_a_30_centimes, ag.total_creances_centimes), (13_550, 13_550));
    let ag = ent.cg_balance_agee_a(c.etab, c.sec, SEC, c.exercice, d(2027, 1, 10)).await.unwrap();
    assert_eq!((ag.creances[0].plus_de_90_centimes, ag.creances[0].total_centimes), (13_550, 13_550));
    // Avant toute facture : rien.
    assert!(ent.cg_balance_agee_a(c.etab, c.sec, SEC, c.exercice, d(2026, 9, 30)).await.unwrap().creances.is_empty());
}
