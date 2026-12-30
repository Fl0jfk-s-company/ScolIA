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

/// Base de test partagée : on ne vide que la comptabilité de l'établissement du test.
async fn vider(ent: &PgEnt, etab: Uuid) {
    let mut c = ent.pool_verif().acquire().await.unwrap();
    sqlx::query("SET session_replication_role = replica")
        .execute(&mut *c)
        .await
        .unwrap();
    for t in [
        "ent_cg_colis",
        "ent_cg_denree_prix",
        "ent_cg_denree_produit",
        "ent_cg_balance_n1",
        "ent_cg_affectation",
        "ent_cg_annexe_texte",
        "ent_cg_inventaire",
        "ent_cg_arrete",
        "ent_cg_post_arrete",
        "ent_cg_livre_inventaire",
        "ent_cg_fonds_dedie",
        "ent_cg_subvention_reprise",
        "ent_cg_amortissement",
        "ent_cg_immobilisation",
        "ent_cg_subvention",
        "ent_cg_sceau_tete",
        "ent_cg_sceau",
        "ent_cg_etat_annuel_ligne",
        "ent_cg_etat_annuel",
        "ent_cg_fec",
        "ent_cg_ecriture_ligne",
        "ent_cg_ecriture",
        "ent_cg_schema_ligne",
        "ent_cg_schema",
        "ent_cg_tiers",
        "ent_cg_compteur",
        "ent_cg_lettrage_ligne",
        "ent_cg_lettrage",
        "ent_cg_balance_cabinet_justification",
        "ent_cg_balance_cabinet_ligne",
        "ent_cg_balance_cabinet",
        "ent_cg_revision_visa",
        "ent_cg_revision_compte",
        "ent_cg_rapprochement_bancaire",
        "ent_cg_mouvement_bancaire",
        "ent_cg_releve",
        "ent_cg_etat_rapprochement",
        "ent_cg_compte_bancaire",
        "ent_cg_caisse_comptage",
        "ent_cg_caisse_operation",
        "ent_cg_caisse",
        "ent_cg_prevision",
        "ent_cg_ecriture_ligne",
        "ent_cg_ecriture",
        "ent_cg_schema_ligne",
        "ent_cg_schema",
        "ent_cg_tiers",
        "ent_cg_compteur",
        "ent_cg_journal",
        "ent_cg_compte",
        "ent_cg_periode",
        "ent_cg_exercice",
        "ent_cg_geste",
        "ent_cg_entite",
    ] {
        sqlx::query(&format!("DELETE FROM {t} WHERE etablissement_id = $1"))
            .bind(etab)
            .execute(&mut *c)
            .await
            .unwrap();
    }
    // La clôture exige que chaque pièce de l'exercice ait son écriture (CGA-227) : les pièces de facturation du jeu de labo,
    // étrangères à la comptabilité de test, sortent de l'exercice.
    for req in [
        "UPDATE ent_fac_facture SET emise_at = emise_at - interval '20 years' WHERE etablissement_id = $1 AND emise_at > '2020-01-01'",
        "UPDATE ent_fac_encaissement SET encaisse_at = encaisse_at - interval '20 years' WHERE etablissement_id = $1 AND encaisse_at > '2020-01-01'",
        "UPDATE ent_fin_rejet SET traite_le = traite_le - interval '20 years' WHERE etablissement_id = $1 AND traite_le > '2020-01-01'",
    ] {
        sqlx::query(req).bind(etab).execute(&mut *c).await.unwrap();
    }
    sqlx::query("SET session_replication_role = DEFAULT")
        .execute(&mut *c)
        .await
        .unwrap();
}

async fn fin_compte(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Uuid {
    let pool = ent.pool_verif();
    if let Some(id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM ent_fin_compte WHERE etablissement_id = $1 LIMIT 1",
    )
    .bind(cast.etablissement_id)
    .fetch_optional(pool)
    .await
    .unwrap()
    {
        return id;
    }
    let entite: (Uuid,) = sqlx::query_as("SELECT ent_fin_entite_par_defaut($1)")
        .bind(cast.etablissement_id)
        .fetch_one(pool)
        .await
        .unwrap();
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
    vider(ent, cast.etablissement_id).await;
    let etab = cast.etablissement_id;
    let (sec, compta) = (cast.administratif.user_id, cast.compta.user_id);
    donner(
        ent,
        etab,
        sec,
        &[
            "comptabilite.parametrer",
            "comptabilite.saisir",
            "comptabilite.valider",
        ],
    )
    .await;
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
        .cg_ouvrir_exercice_a(
            etab,
            sec,
            SEC,
            &OuvrirExerciceBody {
                du: d(2026, 9, 1),
                au: d(2027, 8, 31),
            },
            t(9, 9),
        )
        .await
        .unwrap();
    Cg {
        etab,
        sec,
        compta,
        exercice: ex.id,
        fin_compte: fin_compte(ent, cast).await,
    }
}

async fn tiers(ent: &PgEnt, c: &Cg, type_: &str, fin: Option<Uuid>) -> TiersDto {
    ent.cg_creer_tiers_a(
        c.etab,
        c.sec,
        SEC,
        &CreerTiersBody {
            type_tiers: type_.into(),
            fin_compte_id: fin,
            compte_collectif_numero: None,
        },
        t(9, 10),
    )
    .await
    .unwrap()
}

fn facture(fait: Uuid, jour: NaiveDate, tiers_id: Uuid, ttc: i64, reduction: i64) -> FaitComptable {
    let mut imputations = vec![
        ImputationFait {
            role: "ttc".into(),
            montant_centimes: ttc,
            compte_numero: None,
            tiers_id: Some(tiers_id),
        },
        ImputationFait {
            role: "produit".into(),
            montant_centimes: ttc + reduction,
            compte_numero: Some("706100".into()),
            tiers_id: None,
        },
    ];
    if reduction > 0 {
        imputations.push(ImputationFait {
            role: "reduction".into(),
            montant_centimes: reduction,
            compte_numero: None,
            tiers_id: None,
        });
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
    sqlx::query(sql)
        .execute(ent.pool_verif())
        .await
        .expect_err(sql)
        .to_string()
}

#[tokio::test]
async fn parametrage_droits_exercices_plan_tiers() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    vider(&ent, cast.etablissement_id).await;
    let etab = cast.etablissement_id;
    let (sec, compta) = (cast.administratif.user_id, cast.compta.user_id);
    let corps = CreerEntiteBody {
        raison_sociale: "OGEC".into(),
        siren: None,
        regime: None,
        seuil_double_validation_centimes: None,
    };
    // Aucun droit par défaut (D-017).
    assert!(matches!(
        ent.cg_creer_entite_a(etab, sec, SEC, &corps, t(9, 9)).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.cg_entite_a(etab, compta, COMPTA).await,
        Err(EntDbError::Forbidden)
    ));
    donner(&ent, etab, sec, &["comptabilite.parametrer"]).await;
    invalide(
        ent.cg_creer_entite_a(
            etab,
            sec,
            SEC,
            &CreerEntiteBody {
                raison_sociale: " ".into(),
                ..corps.clone()
            },
            t(9, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_entite_a(
            etab,
            sec,
            SEC,
            &CreerEntiteBody {
                siren: Some("12".into()),
                ..corps.clone()
            },
            t(9, 9),
        )
        .await,
    );
    invalide(
        ent.cg_creer_entite_a(
            etab,
            sec,
            SEC,
            &CreerEntiteBody {
                regime: Some("x".into()),
                ..corps.clone()
            },
            t(9, 9),
        )
        .await,
    );
    let e = ent
        .cg_creer_entite_a(etab, sec, SEC, &corps, t(9, 9))
        .await
        .unwrap();
    assert_eq!(e.nb_journaux, 7);
    assert_eq!(
        e.nb_comptes as usize,
        crate::comptabilite_plan::PLAN_ANC.len()
    );
    assert_eq!(
        e.nb_schemas as usize,
        crate::comptabilite_plan::SCHEMAS.len()
    );
    assert_eq!(e.tva_regime, "non_recuperable");
    en_conflit(ent.cg_creer_entite_a(etab, sec, SEC, &corps, t(9, 9)).await);
    // Lecture : `comptabilite.lire` ; l'inclusion par `parametrer` ouvre la lecture.
    assert_eq!(ent.cg_entite_a(etab, sec, SEC).await.unwrap().id, e.id);

    // Exercices : durée, contiguïté, chevauchement.
    let ouvrir = |du, au| {
        let ent = &ent;
        async move {
            ent.cg_ouvrir_exercice_a(etab, sec, SEC, &OuvrirExerciceBody { du, au }, t(9, 9))
                .await
        }
    };
    invalide(ouvrir(d(2026, 9, 1), d(2026, 9, 1)).await);
    invalide(ouvrir(d(2026, 9, 1), d(2028, 6, 1)).await);
    let ex = ouvrir(d(2026, 9, 1), d(2027, 8, 31)).await.unwrap();
    assert_eq!(ex.periodes.len(), 12);
    assert_eq!(ex.periodes[0].fin, d(2026, 9, 30));
    assert_eq!(ex.periodes[5].fin, d(2027, 2, 28));
    en_conflit(ouvrir(d(2027, 9, 2), d(2028, 8, 31)).await);
    en_conflit(ouvrir(d(2027, 3, 1), d(2028, 2, 29)).await);
    assert_eq!(
        ouvrir(d(2027, 9, 1), d(2028, 8, 31))
            .await
            .unwrap()
            .periodes
            .len(),
        12
    );
    assert_eq!(ent.cg_exercices_a(etab, sec, SEC).await.unwrap().len(), 2);

    // Sous-comptes : prolongent un compte du plan ; héritent la nature.
    let ajout = |n: &str| {
        let ent = &ent;
        let corps = AjouterCompteBody {
            numero: n.into(),
            libelle: "Contribution — option".into(),
        };
        async move {
            ent.cg_ajouter_compte_a(etab, sec, SEC, &corps, t(9, 11))
                .await
        }
    };
    let c = ajout("706150").await.unwrap();
    assert_eq!(c.parent_numero.as_deref(), Some("706100"));
    assert_eq!(c.nature, "general");
    let col = ajout("4110012").await.unwrap();
    assert_eq!(
        (col.parent_numero.as_deref(), col.nature.as_str()),
        (Some("411000"), "tiers_collectif")
    );
    en_conflit(ajout("706150").await);
    invalide(ajout("12").await);
    invalide(ajout("0706150").await);
    invalide(ajout("8999999").await);
    en_conflit(
        ent.cg_activer_compte_a(etab, sec, SEC, "512000", false, t(9, 11))
            .await,
    );
    ent.cg_activer_compte_a(etab, sec, SEC, "706150", false, t(9, 11))
        .await
        .unwrap();
    assert!(
        !ent.cg_plan_a(etab, sec, SEC)
            .await
            .unwrap()
            .iter()
            .find(|c| c.numero == "706150")
            .unwrap()
            .actif
    );
    invalide(
        ent.cg_activer_compte_a(etab, sec, SEC, "999999", true, t(9, 11))
            .await,
    );

    // Tiers : numéros lisibles, jamais de nom ; une famille reprend le compte payeur.
    let fin = fin_compte(&ent, &cast).await;
    let f1 = ent
        .cg_creer_tiers_a(
            etab,
            sec,
            SEC,
            &CreerTiersBody {
                type_tiers: "fournisseur".into(),
                fin_compte_id: None,
                compte_collectif_numero: None,
            },
            t(9, 12),
        )
        .await
        .unwrap();
    let f2 = ent
        .cg_creer_tiers_a(
            etab,
            sec,
            SEC,
            &CreerTiersBody {
                type_tiers: "fournisseur".into(),
                fin_compte_id: None,
                compte_collectif_numero: None,
            },
            t(9, 12),
        )
        .await
        .unwrap();
    assert_eq!(
        (f1.numero.as_str(), f2.numero.as_str()),
        ("F000001", "F000002")
    );
    assert_eq!(f1.compte_collectif_numero, "401000");
    let fam = tiers(
        &ent,
        &Cg {
            etab,
            sec,
            compta,
            exercice: ex.id,
            fin_compte: fin,
        },
        "famille",
        Some(fin),
    )
    .await;
    assert!(fam.numero.starts_with('C') && fam.numero.len() == 7);
    en_conflit(
        ent.cg_creer_tiers_a(
            etab,
            sec,
            SEC,
            &CreerTiersBody {
                type_tiers: "famille".into(),
                fin_compte_id: Some(fin),
                compte_collectif_numero: None,
            },
            t(9, 12),
        )
        .await,
    );
    invalide(
        ent.cg_creer_tiers_a(
            etab,
            sec,
            SEC,
            &CreerTiersBody {
                type_tiers: "famille".into(),
                fin_compte_id: None,
                compte_collectif_numero: None,
            },
            t(9, 12),
        )
        .await,
    );
    invalide(
        ent.cg_creer_tiers_a(
            etab,
            sec,
            SEC,
            &CreerTiersBody {
                type_tiers: "fournisseur".into(),
                fin_compte_id: Some(fin),
                compte_collectif_numero: None,
            },
            t(9, 12),
        )
        .await,
    );
    invalide(
        ent.cg_creer_tiers_a(
            etab,
            sec,
            SEC,
            &CreerTiersBody {
                type_tiers: "fournisseur".into(),
                fin_compte_id: None,
                compte_collectif_numero: Some("512000".into()),
            },
            t(9, 12),
        )
        .await,
    );
    invalide(
        ent.cg_creer_tiers_a(
            etab,
            sec,
            SEC,
            &CreerTiersBody {
                type_tiers: "robot".into(),
                fin_compte_id: None,
                compte_collectif_numero: None,
            },
            t(9, 12),
        )
        .await,
    );
}

#[tokio::test]
async fn comptabiliser_idempotent_equilibre_recalcul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let fait = Uuid::new_v4();
    let e1 = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(fait, d(2026, 10, 5), fam.id, 9_000, 1_000),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            e1.etat.as_str(),
            e1.journal_code.as_str(),
            e1.total_centimes
        ),
        ("brouillard", "VT", 10_000)
    );
    assert_eq!(e1.lignes.len(), 3);
    assert!(e1.lignes.iter().any(|l| l.compte_numero == "411000"
        && l.tiers_numero.as_deref() == Some(fam.numero.as_str())
        && l.debit_centimes == 9_000));
    assert!(e1
        .lignes
        .iter()
        .any(|l| l.compte_numero == "709000" && l.debit_centimes == 1_000));
    assert!(e1
        .lignes
        .iter()
        .any(|l| l.compte_numero == "706100" && l.credit_centimes == 10_000));
    // R-CG1 : idempotent (le second appel, même avec d'autres montants, ne change rien).
    let e2 = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(fait, d(2026, 10, 5), fam.id, 5_000, 0),
            false,
            t(9, 14),
        )
        .await
        .unwrap();
    assert_eq!(e2, e1);
    // R-CG9 : le brouillard se recalcule (même clé), il garde son identité.
    let e3 = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(fait, d(2026, 10, 5), fam.id, 5_000, 0),
            true,
            t(9, 15),
        )
        .await
        .unwrap();
    assert_eq!(
        (e3.id, e3.total_centimes, e3.lignes.len()),
        (e1.id, 5_000, 2)
    );
    // Refus : déséquilibre, rôle inconnu, montant nul, type inconnu, date hors exercice, compte collectif ou inconnu, tiers manquant.
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 1_000);
    f.imputations[1].montant_centimes += 1;
    invalide(
        ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13))
            .await,
    );
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations.push(ImputationFait {
        role: "inconnu".into(),
        montant_centimes: 1,
        compte_numero: None,
        tiers_id: None,
    });
    invalide(
        ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13))
            .await,
    );
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations[0].montant_centimes = 0;
    invalide(
        ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13))
            .await,
    );
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.type_fait = "inconnu_xyz".into();
    invalide(
        ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13))
            .await,
    );
    invalide(
        ent.cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2030, 1, 1), fam.id, 9_000, 0),
            false,
            t(9, 13),
        )
        .await,
    );
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations[1].compte_numero = Some("411000".into());
    invalide(
        ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13))
            .await,
    );
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations[1].compte_numero = Some("123456".into());
    invalide(
        ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13))
            .await,
    );
    let mut f = facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 9_000, 0);
    f.imputations[0].tiers_id = None;
    invalide(
        ent.cg_comptabiliser(c.etab, c.sec, &f, false, t(9, 13))
            .await,
    );
    // Après validation, plus de recalcul (R-CG9) : contrepasser.
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![e1.id],
        },
        t(9, 16),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(fait, d(2026, 10, 5), fam.id, 7_000, 0),
            true,
            t(9, 17),
        )
        .await,
    );
    // Une écriture automatique n'est jamais saisie à la main : la table le refuse.
    let m = sql_echoue(
        &ent,
        &format!(
            "UPDATE ent_cg_ecriture SET saisie_manuelle = true WHERE id = '{}'",
            e1.id
        ),
    )
    .await;
    assert!(m.contains("immuable"), "{m}");
}

#[tokio::test]
async fn validation_numerotation_chainage_immuabilite() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let mut ids = Vec::new();
    for i in 0..3 {
        ids.push(
            ent.cg_comptabiliser(
                c.etab,
                c.sec,
                &facture(
                    Uuid::new_v4(),
                    d(2026, 10, 5 + i),
                    fam.id,
                    1_000 * (i as i64 + 1),
                    0,
                ),
                false,
                t(9, 13),
            )
            .await
            .unwrap()
            .id,
        );
    }
    // Tout ou rien : un identifiant inconnu fait échouer l'ensemble, rien n'est numéroté.
    assert!(ent
        .cg_valider_a(
            c.etab,
            c.compta,
            COMPTA,
            &ValiderBody {
                ecriture_ids: vec![ids[0], Uuid::new_v4()]
            },
            t(9, 16)
        )
        .await
        .is_err());
    assert_eq!(
        ent.cg_ecriture_a(c.etab, c.compta, COMPTA, ids[0])
            .await
            .unwrap()
            .etat,
        "brouillard"
    );
    // Sans le droit de valider : refusé.
    assert!(matches!(
        ent.cg_valider_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            &ValiderBody {
                ecriture_ids: ids.clone()
            },
            t(9, 16)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let v = ent
        .cg_valider_a(
            c.etab,
            c.compta,
            COMPTA,
            &ValiderBody {
                ecriture_ids: ids.clone(),
            },
            t(9, 16),
        )
        .await
        .unwrap();
    let nums: Vec<i64> = v.iter().map(|e| e.numero.unwrap()).collect();
    assert_eq!(
        nums,
        vec![1, 2, 3],
        "numéros continus, dans l'ordre des dates"
    );
    assert!(v.iter().all(|e| e.etat == "validee"
        && e.empreinte.as_ref().is_some_and(|x| x.len() == 64)
        && e.valide_le.is_some()));
    let (e0, e1) = (
        v[0].empreinte.clone().unwrap(),
        v[1].empreinte.clone().unwrap(),
    );
    assert_ne!(e0, e1);
    en_conflit(
        ent.cg_valider_a(
            c.etab,
            c.compta,
            COMPTA,
            &ValiderBody {
                ecriture_ids: vec![ids[0]],
            },
            t(9, 17),
        )
        .await,
    );
    // La suivante prend le numéro 4, chaînée à la 3.
    let n4 = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 9), fam.id, 500, 0),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    let v4 = ent
        .cg_valider_a(
            c.etab,
            c.compta,
            COMPTA,
            &ValiderBody {
                ecriture_ids: vec![n4.id],
            },
            t(9, 18),
        )
        .await
        .unwrap();
    assert_eq!(v4[0].numero, Some(4));
    let prec: Option<String> =
        sqlx::query_scalar("SELECT empreinte_precedente FROM ent_cg_ecriture WHERE id = $1")
            .bind(n4.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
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
    let brouillon = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 10), fam.id, 700, 0),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    sqlx::query("UPDATE ent_cg_ecriture_ligne SET debit_centimes = 8 WHERE ecriture_id = $1 AND debit_centimes > 0").bind(brouillon.id).execute(ent.pool_verif()).await.unwrap();
    invalide(
        ent.cg_valider_a(
            c.etab,
            c.compta,
            COMPTA,
            &ValiderBody {
                ecriture_ids: vec![brouillon.id],
            },
            t(9, 19),
        )
        .await,
    );
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_ecriture SET etat = 'validee', numero = 50, valide_le = now(), valide_par_user_id = '{}', empreinte = repeat('a', 64) WHERE id = '{}'", c.compta, brouillon.id)).await;
    assert!(m.contains("déséquilibrée"), "{m}");
    // Une écriture sans pièce ne se valide pas (R-CG13) : la base le refuse aussi.
    let sans_piece = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 11), fam.id, 300, 0),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    sqlx::query("UPDATE ent_cg_ecriture SET piece_ref = NULL WHERE id = $1")
        .bind(sans_piece.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    invalide(
        ent.cg_valider_a(
            c.etab,
            c.compta,
            COMPTA,
            &ValiderBody {
                ecriture_ids: vec![sans_piece.id],
            },
            t(9, 19),
        )
        .await,
    );
}

#[tokio::test]
async fn saisie_manuelle_regles() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let ligne = |compte: &str, debit, credit| LigneOdBody {
        compte_numero: compte.into(),
        section_activite_id: None,
        tiers_id: None,
        libelle: None,
        debit_centimes: debit,
        credit_centimes: credit,
        echeance: None,
    };
    let od =
        |lignes: Vec<LigneOdBody>, piece: Option<&str>, journal: Option<&str>, jour| SaisirOdBody {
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
    let b = od(
        vec![ligne("627000", 100, 0), ligne("512000", 0, 100)],
        Some("RIB-1"),
        None,
        jour,
    );
    assert!(matches!(
        ent.cg_saisir_od_a(c.etab, cast.prof.user_id, "prof", &b, t(9, 13))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Déséquilibre, ligne double, une seule ligne, pièce manquante, journal des ventes, compte inconnu ou inactif.
    invalide(
        saisir(od(
            vec![ligne("627000", 100, 0), ligne("512000", 0, 99)],
            Some("P"),
            None,
            jour,
        ))
        .await,
    );
    invalide(
        saisir(od(
            vec![ligne("627000", 100, 100), ligne("512000", 0, 0)],
            Some("P"),
            None,
            jour,
        ))
        .await,
    );
    invalide(saisir(od(vec![ligne("627000", 100, 0)], Some("P"), None, jour)).await);
    invalide(
        saisir(od(
            vec![ligne("627000", 100, 0), ligne("512000", 0, 100)],
            None,
            None,
            jour,
        ))
        .await,
    );
    invalide(
        saisir(od(
            vec![ligne("627000", 100, 0), ligne("512000", 0, 100)],
            Some("P"),
            Some("VT"),
            jour,
        ))
        .await,
    );
    invalide(
        saisir(od(
            vec![ligne("627000", 100, 0), ligne("999999", 0, 100)],
            Some("P"),
            None,
            jour,
        ))
        .await,
    );
    invalide(
        saisir(od(
            vec![ligne("627000", 100, 0), ligne("411000", 0, 100)],
            Some("P"),
            None,
            jour,
        ))
        .await,
    ); // collectif sans tiers
       // R-CG12 : jamais sur une famille.
    let mut l = ligne("411000", 0, 100);
    l.tiers_id = Some(fam.id);
    invalide(saisir(od(vec![ligne("627000", 100, 0), l], Some("P"), None, jour)).await);
    // À-nouveaux : pas de pièce exigée.
    let an = saisir(od(
        vec![ligne("512000", 100, 0), ligne("110000", 0, 100)],
        None,
        Some("AN"),
        jour,
    ))
    .await
    .unwrap();
    assert_eq!(an.journal_code, "AN");
    // OD valide : brouillard, validation par un autre.
    let ok = saisir(od(
        vec![ligne("627000", 100, 0), ligne("512000", 0, 100)],
        Some("RIB-1"),
        None,
        jour,
    ))
    .await
    .unwrap();
    assert!(ok.saisie_manuelle && ok.etat == "brouillard" && ok.origine_type.is_none());
    // R-CG23 : une saisie sur un compte sensible (fonds propres) ne se valide pas par son auteur.
    let sensible = saisir(od(
        vec![ligne("512000", 100, 0), ligne("101000", 0, 100)],
        Some("PV-AG"),
        None,
        jour,
    ))
    .await
    .unwrap();
    assert!(matches!(
        ent.cg_valider_a(
            c.etab,
            c.sec,
            SEC,
            &ValiderBody {
                ecriture_ids: vec![sensible.id]
            },
            t(9, 14)
        )
        .await,
        Err(EntDbError::Refus(crate::service::RefusMetier::Interdit, _))
    ));
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![sensible.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();
    // Une saisie ordinaire peut être validée par son auteur, sous le seuil (5 000 000 de centimes).
    ent.cg_valider_a(
        c.etab,
        c.sec,
        SEC,
        &ValiderBody {
            ecriture_ids: vec![ok.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();
    // Au dessus du seuil : un autre valide.
    let gros = saisir(od(
        vec![ligne("627000", 5_000_000, 0), ligne("512000", 0, 5_000_000)],
        Some("P-GROS"),
        None,
        jour,
    ))
    .await
    .unwrap();
    assert!(ent
        .cg_valider_a(
            c.etab,
            c.sec,
            SEC,
            &ValiderBody {
                ecriture_ids: vec![gros.id]
            },
            t(9, 14)
        )
        .await
        .is_err());
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![gros.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn contrepassation_et_balance() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let e = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    let v = ent
        .cg_valider_a(
            c.etab,
            c.compta,
            COMPTA,
            &ValiderBody {
                ecriture_ids: vec![e.id],
            },
            t(9, 14),
        )
        .await
        .unwrap()
        .remove(0);
    let corps = ContrepasserBody {
        motif: "Erreur de tarif".into(),
        date: None,
    };
    // Brouillard : pas de contrepassation ; motif exigé.
    let b = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 100, 0),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    en_conflit(
        ent.cg_contrepasser_a(c.etab, c.compta, COMPTA, b.id, &corps, t(9, 15))
            .await,
    );
    invalide(
        ent.cg_contrepasser_a(
            c.etab,
            c.compta,
            COMPTA,
            v.id,
            &ContrepasserBody {
                motif: "x".into(),
                date: None,
            },
            t(9, 15),
        )
        .await,
    );
    assert!(matches!(
        ent.cg_contrepasser_a(c.etab, cast.prof.user_id, "prof", v.id, &corps, t(9, 15))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let cp = ent
        .cg_contrepasser_a(c.etab, c.compta, COMPTA, v.id, &corps, t(9, 15))
        .await
        .unwrap();
    assert_eq!(
        (
            cp.etat.as_str(),
            cp.contrepasse_ecriture_id,
            cp.journal_code.as_str()
        ),
        ("validee", Some(v.id), "VT")
    );
    assert_eq!(
        cp.date_ecriture,
        d(2026, 12, 9),
        "datée du jour (Europe/Paris)"
    );
    assert!(cp.libelle.starts_with("Contrepassation VT-1"));
    assert!(cp.numero.unwrap() > v.numero.unwrap());
    // Lignes inversées.
    for l in &v.lignes {
        let inv = cp.lignes.iter().find(|x| x.ordre == l.ordre).unwrap();
        assert_eq!(
            (inv.debit_centimes, inv.credit_centimes),
            (l.credit_centimes, l.debit_centimes)
        );
        assert_eq!(inv.compte_numero, l.compte_numero);
    }
    en_conflit(
        ent.cg_contrepasser_a(c.etab, c.compta, COMPTA, v.id, &corps, t(9, 16))
            .await,
    );
    en_conflit(
        ent.cg_contrepasser_a(c.etab, c.compta, COMPTA, cp.id, &corps, t(9, 16))
            .await,
    );
    // La balance : débit = crédit, et les comptes de la facture sont soldés par la contrepassation.
    let bal = ent
        .cg_balance_a(c.etab, c.compta, COMPTA, c.exercice)
        .await
        .unwrap();
    assert_eq!(
        bal.iter().map(|l| l.debit_centimes).sum::<i64>(),
        bal.iter().map(|l| l.credit_centimes).sum::<i64>()
    );
    let l706 = bal.iter().find(|l| l.compte_numero == "706100").unwrap();
    assert_eq!(
        (l706.debit_centimes, l706.credit_centimes),
        (10_000, 10_000)
    );
    // Liste filtrée.
    let valides = ent
        .cg_ecritures_a(
            c.etab,
            c.compta,
            COMPTA,
            c.exercice,
            Some("validee"),
            Some("VT"),
        )
        .await
        .unwrap();
    assert_eq!(valides.len(), 2);
    // Tous journaux confondus, les plus récentes d'abord.
    let toutes = ent
        .cg_ecritures_a(c.etab, c.compta, COMPTA, c.exercice, None, None)
        .await
        .unwrap();
    assert!(
        toutes.len() >= 3
            && toutes
                .windows(2)
                .all(|p| p[0].date_ecriture >= p[1].date_ecriture)
    );
    assert_eq!(
        ent.cg_ecritures_a(
            c.etab,
            c.compta,
            COMPTA,
            c.exercice,
            Some("brouillard"),
            None
        )
        .await
        .unwrap()
        .len(),
        1
    );
    invalide(
        ent.cg_ecritures_a(c.etab, c.compta, COMPTA, c.exercice, Some("x"), None)
            .await,
    );
}

#[tokio::test]
async fn cloture_de_periode() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let ex = ent
        .cg_exercices_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap()
        .remove(0);
    let p = |i: usize| ex.periodes[i].id;
    // Dans l'ordre seulement.
    en_conflit(
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(1), t(9, 14))
            .await,
    );
    // Un brouillard daté dans la période bloque sa clôture.
    let b = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 9, 15), fam.id, 1_000, 0),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    en_conflit(
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(0), t(9, 14))
            .await,
    );
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![b.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(0), t(9, 15))
            .await
            .unwrap()
            .etat,
        "close"
    );
    en_conflit(
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p(0), t(9, 15))
            .await,
    );
    // R-CG8 : un fait daté dans la période close se date dans la première période ouverte, sa date d'origine conservée.
    let tard = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 9, 20), fam.id, 500, 0),
            false,
            t(9, 16),
        )
        .await
        .unwrap();
    assert_eq!(
        (tard.date_ecriture, tard.date_piece),
        (d(2026, 10, 1), Some(d(2026, 9, 20)))
    );
    // Une saisie manuelle n'est pas reportée en silence.
    let l = |n: &str, dd, cc| LigneOdBody {
        compte_numero: n.into(),
        section_activite_id: None,
        tiers_id: None,
        libelle: None,
        debit_centimes: dd,
        credit_centimes: cc,
        echeance: None,
    };
    en_conflit(
        ent.cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &SaisirOdBody {
                journal_code: None,
                date_ecriture: d(2026, 9, 25),
                date_piece: None,
                piece_ref: Some("P".into()),
                libelle: "x".into(),
                lignes: vec![l("627000", 1, 0), l("512000", 0, 1)],
            },
            t(9, 16),
        )
        .await,
    );
    // La base refuse l'écriture validée dans une période close, et la réouverture.
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_periode SET etat = 'ouverte', close_le = NULL, close_par_user_id = NULL WHERE id = '{}'", p(0))).await;
    assert!(m.contains("ne se rouvre pas") || m.contains("check"), "{m}");
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_ecriture SET etat = 'validee', numero = 77, valide_le = now(), valide_par_user_id = '{}', empreinte = repeat('b', 64), date_ecriture = DATE '2026-09-20' WHERE id = '{}'", c.compta, tard.id)).await;
    assert!(m.contains("période") || m.contains("close"), "{m}");
    assert!(
        ent.cg_exercices_a(c.etab, c.compta, COMPTA).await.unwrap()[0].periodes[0].etat == "close"
    );
}

#[tokio::test]
async fn integrite_detecte_les_alterations() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let mut ids = Vec::new();
    for i in 0..4 {
        ids.push(
            ent.cg_comptabiliser(
                c.etab,
                c.sec,
                &facture(Uuid::new_v4(), d(2026, 10, 5 + i), fam.id, 1_000, 0),
                false,
                t(9, 13),
            )
            .await
            .unwrap()
            .id,
        );
    }
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: ids.clone(),
        },
        t(9, 14),
    )
    .await
    .unwrap();
    let propre = ent
        .cg_verifier_integrite_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15))
        .await
        .unwrap();
    assert_eq!(
        (propre.ecritures_controlees, propre.anomalies.len()),
        (4, 0)
    );
    // Altérations faites hors du service, déclencheurs coupés (administrateur de base).
    let mut cx = ent.pool_verif().acquire().await.unwrap();
    sqlx::query("SET session_replication_role = replica")
        .execute(&mut *cx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_cg_ecriture_ligne SET debit_centimes = debit_centimes + 1 WHERE ecriture_id = $1 AND debit_centimes > 0").bind(ids[0]).execute(&mut *cx).await.unwrap();
    sqlx::query("UPDATE ent_cg_ecriture SET numero = 9 WHERE id = $1")
        .bind(ids[3])
        .execute(&mut *cx)
        .await
        .unwrap();
    sqlx::query("SET session_replication_role = DEFAULT")
        .execute(&mut *cx)
        .await
        .unwrap();
    drop(cx);
    let r = ent
        .cg_verifier_integrite_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16))
        .await
        .unwrap();
    let a = |code: &str, n: i64| {
        r.anomalies
            .iter()
            .any(|x| x.code == code && x.numero == Some(n))
    };
    assert!(
        a("desequilibre", 1) && a("empreinte_invalide", 1),
        "{:?}",
        r.anomalies
    );
    assert!(
        a("trou_numerotation", 9) && a("empreinte_invalide", 9),
        "{:?}",
        r.anomalies
    );
    let gestes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE action = 'integrite_controlee' AND etablissement_id = $1").bind(c.etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(gestes, 2);
}

#[tokio::test]
async fn schemas_figes_et_gestes_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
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
        assert!(
            m.contains("schéma comptable") || m.contains("ajout seul"),
            "{sql} : {m}"
        );
    }
    // Un compte référencé par une écriture ne se supprime pas ; un tiers non plus (RESTRICT).
    let m = sql_echoue(&ent, "DELETE FROM ent_cg_compte WHERE numero = '512000'").await;
    assert!(!m.is_empty(), "{m}");
}

/// §35.5 FEC : seules les écritures validées, dans l'ordre de validation, tiers par leur numéro, fichier conforme au validateur ;
/// droit `comptabilite.exporter` distinct ; exercice provisoire tant qu'il n'est pas clos.
#[tokio::test]
async fn fec_ecritures_validees_conforme() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.compta, &["comptabilite.exporter"]).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    let b = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 4_550, 0),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    // Un brouillard n'apparaît pas au FEC.
    ent.cg_comptabiliser(
        c.etab,
        c.sec,
        &facture(Uuid::new_v4(), d(2026, 10, 7), fam.id, 100, 0),
        false,
        t(9, 13),
    )
    .await
    .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![a.id, b.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();

    // Droit : la validation ne donne pas l'export ; un professeur n'a rien.
    assert!(matches!(
        ent.cg_fec_a(c.etab, c.sec, SEC, c.exercice, t(9, 15)).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.cg_fec_a(c.etab, cast.prof.user_id, "prof", c.exercice, t(9, 15))
            .await,
        Err(EntDbError::Forbidden)
    ));
    invalide(
        ent.cg_fec_a(c.etab, c.compta, COMPTA, Uuid::new_v4(), t(9, 15))
            .await,
    );

    let fec = ent
        .cg_fec_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15))
        .await
        .unwrap();
    assert_eq!(fec.nom_fichier, "123456789FEC20270831.txt");
    assert!(fec.provisoire);
    assert_eq!(fec.nb_ecritures, 2);
    assert_eq!(fec.controles, Vec::<String>::new(), "{}", fec.contenu);
    let lignes: Vec<Vec<&str>> = fec
        .contenu
        .lines()
        .skip(1)
        .map(|l| l.split('\t').collect())
        .collect();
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
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action = 'fec_produit'",
    )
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
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![a.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();

    // Contrôles rouges : périodes ouvertes, pas d'exercice suivant.
    let pre = ent
        .cg_preparer_cloture_a(c.etab, c.compta, COMPTA, c.exercice)
        .await
        .unwrap();
    assert!(!pre.pret);
    assert_eq!(pre.resultat_centimes, 9_000);
    let rouge: Vec<&str> = pre
        .controles
        .iter()
        .filter(|x| !x.ok)
        .map(|x| x.code.as_str())
        .collect();
    assert_eq!(rouge, vec!["periodes_closes", "exercice_suivant"]);
    en_conflit(
        ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 15))
            .await,
    );
    interdit(
        ent.cg_cloturer_exercice_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15))
            .await,
    );
    invalide(
        ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, Uuid::new_v4(), t(9, 15))
            .await,
    );

    let suivant = ent
        .cg_ouvrir_exercice_a(
            c.etab,
            c.sec,
            SEC,
            &OuvrirExerciceBody {
                du: d(2027, 9, 1),
                au: d(2028, 8, 31),
            },
            t(9, 16),
        )
        .await
        .unwrap();
    let ex = ent
        .cg_exercices_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == c.exercice)
        .unwrap();
    for p in &ex.periodes {
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p.id, t(9, 17))
            .await
            .unwrap();
    }
    // La première période de l'exercice suivant est déjà close : les à-nouveaux se datent de la première période ouverte.
    let ex_suivant = ent
        .cg_exercices_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == suivant.id)
        .unwrap();
    ent.cg_cloturer_periode_a(
        c.etab,
        c.compta,
        COMPTA,
        ex_suivant.periodes[0].id,
        t(9, 17),
    )
    .await
    .unwrap();
    let pre = ent
        .cg_preparer_cloture_a(c.etab, c.compta, COMPTA, c.exercice)
        .await
        .unwrap();
    assert!(pre.pret, "{pre:?}");

    let r = ent
        .cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 18))
        .await
        .unwrap();
    assert_eq!(
        (r.prochain_exercice_id, r.nb_lignes, r.resultat_centimes),
        (suivant.id, 2, 9_000)
    );
    let an = r.ecriture_a_nouveaux_id.expect("écriture d'à-nouveaux");
    let e = ent
        .cg_ecriture_a(c.etab, c.compta, COMPTA, an)
        .await
        .unwrap();
    assert_eq!(
        (e.etat.as_str(), e.date_ecriture),
        ("validee", d(2027, 10, 1))
    );
    let bal = ent
        .cg_balance_a(c.etab, c.compta, COMPTA, suivant.id)
        .await
        .unwrap();
    let cl = bal
        .iter()
        .find(|l| l.compte_numero == "411000")
        .expect("411 reporté");
    assert_eq!((cl.debit_centimes, cl.credit_centimes), (9_000, 0));
    let res = bal
        .iter()
        .find(|l| l.compte_numero == "120000")
        .expect("résultat reporté");
    assert_eq!((res.debit_centimes, res.credit_centimes), (0, 9_000));
    assert!(
        bal.iter().all(|l| !l.compte_numero.starts_with(['6', '7'])),
        "aucun compte de gestion reporté"
    );
    // Le report du 411 garde son tiers.
    let avec_tiers: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_ecriture_ligne WHERE ecriture_id = $1 AND tiers_id = $2",
    )
    .bind(an)
    .bind(fam.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avec_tiers, 1);

    // L'exercice est clos et immuable ; ni double clôture, ni réouverture, ni saisie datée dedans.
    let ex = ent
        .cg_exercices_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == c.exercice)
        .unwrap();
    assert_eq!(ex.etat, "clos");
    en_conflit(
        ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 19))
            .await,
    );
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_exercice SET etat = 'ouvert', clos_le = NULL, clos_par_user_id = NULL WHERE id = '{}'", c.exercice)).await;
    assert!(m.contains("clos") || m.contains("immuable"), "{m}");
    let l = |n: &str, dd, cc| LigneOdBody {
        compte_numero: n.into(),
        section_activite_id: None,
        tiers_id: None,
        libelle: None,
        debit_centimes: dd,
        credit_centimes: cc,
        echeance: None,
    };
    en_conflit(
        ent.cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &SaisirOdBody {
                journal_code: None,
                date_ecriture: d(2027, 8, 20),
                date_piece: None,
                piece_ref: Some("P".into()),
                libelle: "x".into(),
                lignes: vec![l("627000", 1, 0), l("512000", 0, 1)],
            },
            t(9, 20),
        )
        .await,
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
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let l = |n: &str, t: Option<&str>, dd, cc| LigneRepriseBody {
        compte_numero: n.into(),
        tiers_numero: t.map(String::from),
        debit_centimes: dd,
        credit_centimes: cc,
    };
    let corps = |total_d, total_c, lignes| ReprendreBalanceBody {
        reference: "Balance 2026-08-31".into(),
        total_debit_centimes: total_d,
        total_credit_centimes: total_c,
        lignes,
    };
    let bonnes = vec![
        l("411000", Some(fam.numero.as_str()), 120_000, 0),
        l("512000", None, 300_000, 0),
        l("101000", None, 0, 420_000),
    ];
    interdit(
        ent.cg_reprendre_balance_a(
            c.etab,
            c.compta,
            COMPTA,
            c.exercice,
            &corps(420_000, 420_000, bonnes.clone()),
            t(9, 15),
        )
        .await,
    );
    // Écart avec la balance officielle, déséquilibre, compte de gestion, tiers manquant ou inconnu : refusés, rien d'écrit.
    invalide(
        ent.cg_reprendre_balance_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &corps(430_000, 420_000, bonnes.clone()),
            t(9, 15),
        )
        .await,
    );
    invalide(
        ent.cg_reprendre_balance_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &corps(
                420_000,
                420_000,
                vec![l("512000", None, 100, 0), l("101000", None, 0, 90)],
            ),
            t(9, 15),
        )
        .await,
    );
    invalide(
        ent.cg_reprendre_balance_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &corps(
                100,
                100,
                vec![l("606100", None, 100, 0), l("101000", None, 0, 100)],
            ),
            t(9, 15),
        )
        .await,
    );
    invalide(
        ent.cg_reprendre_balance_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &corps(
                120_000,
                120_000,
                vec![l("411000", None, 120_000, 0), l("101000", None, 0, 120_000)],
            ),
            t(9, 15),
        )
        .await,
    );
    invalide(
        ent.cg_reprendre_balance_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &corps(
                120_000,
                120_000,
                vec![
                    l("411000", Some("C999999"), 120_000, 0),
                    l("101000", None, 0, 120_000),
                ],
            ),
            t(9, 15),
        )
        .await,
    );
    let r = ent
        .cg_reprendre_balance_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &corps(420_000, 420_000, bonnes.clone()),
            t(9, 16),
        )
        .await
        .unwrap();
    assert_eq!((r.nb_lignes, r.total_centimes), (3, 420_000));
    let e = ent
        .cg_ecriture_a(c.etab, c.compta, COMPTA, r.ecriture_id)
        .await
        .unwrap();
    assert_eq!(
        (e.etat.as_str(), e.date_ecriture),
        ("validee", d(2026, 9, 1))
    );
    let bal = ent
        .cg_balance_a(c.etab, c.compta, COMPTA, c.exercice)
        .await
        .unwrap();
    assert_eq!(bal.iter().map(|x| x.debit_centimes).sum::<i64>(), 420_000);
    assert_eq!(
        bal.iter()
            .find(|x| x.compte_numero == "411000")
            .unwrap()
            .debit_centimes,
        120_000
    );
    // Une seule fois.
    en_conflit(
        ent.cg_reprendre_balance_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &corps(420_000, 420_000, bonnes),
            t(9, 17),
        )
        .await,
    );
}

/// CG16a : sceau posé sur un exercice propre, ajout seul, contrôle conforme puis altération (déclencheurs coupés) détectée.
#[tokio::test]
async fn sceaux_d_inalterabilite() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    invalide(
        ent.cg_sceller_a(c.etab, c.sec, SEC, c.exercice, t(9, 12))
            .await,
    );
    let mut ids = Vec::new();
    for i in 0..3 {
        ids.push(
            ent.cg_comptabiliser(
                c.etab,
                c.sec,
                &facture(Uuid::new_v4(), d(2026, 10, 5 + i), fam.id, 1_000, 0),
                false,
                t(9, 13),
            )
            .await
            .unwrap()
            .id,
        );
    }
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: ids.clone(),
        },
        t(9, 14),
    )
    .await
    .unwrap();
    interdit(
        ent.cg_sceller_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15))
            .await,
    );
    let s1 = ent
        .cg_sceller_a(c.etab, c.sec, SEC, c.exercice, t(9, 15))
        .await
        .unwrap();
    assert_eq!((s1.numero, s1.nb_ecritures, s1.nb_journaux), (1, 3, 1));
    let ctl = ent
        .cg_controler_sceaux_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16))
        .await
        .unwrap();
    assert_eq!(ctl.len(), 1);
    assert!(ctl[0].conforme, "{:?}", ctl[0].anomalies);
    // L'archive est vérifiée par l'outil autonome, sans la base : propre, puis altérée hors ligne.
    donner(&ent, c.etab, c.compta, &["comptabilite.exporter"]).await;
    interdit(
        ent.cg_archive_a(c.etab, c.sec, SEC, c.exercice, t(9, 16))
            .await,
    );
    let archive = ent
        .cg_archive_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16))
        .await
        .unwrap();
    assert_eq!((archive.ecritures.len(), archive.sceaux.len()), (3, 1));
    let json = serde_json::to_string(&archive).unwrap();
    let lue: ent_verif::Archive = serde_json::from_str(&json).unwrap();
    assert_eq!(ent_verif::verifier(&lue), Vec::<String>::new());
    let mut alteree: ent_verif::Archive = serde_json::from_str(&json).unwrap();
    alteree.ecritures[1].lignes[0].debit_centimes += 1;
    assert!(!ent_verif::verifier(&alteree).is_empty());
    // Ajout seul en base.
    let m = sql_echoue(
        &ent,
        &format!(
            "UPDATE ent_cg_sceau SET nb_ecritures = 9 WHERE id = '{}'",
            s1.id
        ),
    )
    .await;
    assert!(m.contains("ajout seul"), "{m}");
    let m = sql_echoue(
        &ent,
        &format!("DELETE FROM ent_cg_sceau_tete WHERE sceau_id = '{}'", s1.id),
    )
    .await;
    assert!(m.contains("ajout seul"), "{m}");
    // Une écriture ajoutée après le sceau n'altère pas le premier ; un second sceau prend le numéro suivant.
    let n = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 9), fam.id, 500, 0),
            false,
            t(9, 17),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![n.id],
        },
        t(9, 18),
    )
    .await
    .unwrap();
    assert!(
        ent.cg_controler_sceaux_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 19))
            .await
            .unwrap()[0]
            .conforme
    );
    assert_eq!(
        ent.cg_sceller_a(c.etab, c.sec, SEC, c.exercice, t(9, 20))
            .await
            .unwrap()
            .numero,
        2
    );
    // Altération hors du service (déclencheurs coupés) : la tête du premier sceau ne correspond plus.
    {
        let mut cx = ent.pool_verif().acquire().await.unwrap();
        sqlx::query("SET session_replication_role = replica")
            .execute(&mut *cx)
            .await
            .unwrap();
        sqlx::query("UPDATE ent_cg_ecriture SET empreinte = repeat('c', 64) WHERE id = $1")
            .bind(n.id)
            .execute(&mut *cx)
            .await
            .unwrap();
        sqlx::query("SET session_replication_role = DEFAULT")
            .execute(&mut *cx)
            .await
            .unwrap();
    }
    let ctl = ent
        .cg_controler_sceaux_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 21))
        .await
        .unwrap();
    assert!(
        ctl.iter()
            .any(|x| !x.conforme && x.anomalies.iter().any(|a| a.contains("a changé"))),
        "{ctl:?}"
    );
    // Un sceau n'est plus posé sur un exercice dont l'intégrité est rompue.
    en_conflit(
        ent.cg_sceller_a(c.etab, c.sec, SEC, c.exercice, t(9, 22))
            .await,
    );
}

/// CG11 : clé de répartition (poids, même axe), application à une ligne en parts exactes, unités d'œuvre, coûts de revient et
/// synthèse (somme analytique = somme comptable).
#[tokio::test]
async fn cles_unites_et_synthese_analytique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let axes = ent.cg_axes_a(c.etab, c.sec, SEC).await.unwrap();
    let activite = axes.iter().find(|a| a.code == "activite").unwrap();
    let section = |code: &str| {
        activite
            .sections
            .iter()
            .find(|s| s.code == code)
            .unwrap()
            .id
    };
    let (resto, ens) = (section("restauration"), section("enseignement"));
    let sejour = ent
        .cg_creer_section_a(
            c.etab,
            c.sec,
            SEC,
            &CreerSectionBody {
                axe_code: "sejour".into(),
                code: "rome".into(),
                libelle: "Rome".into(),
            },
            t(9, 20),
        )
        .await
        .unwrap();
    let cle = |code: &str, mode: &str, parts: Vec<(Uuid, i64)>| DefinirCleBody {
        code: code.into(),
        libelle: "Clé de test".into(),
        mode: mode.into(),
        parts: parts
            .into_iter()
            .map(|(section_id, poids)| ClePartBody { section_id, poids })
            .collect(),
    };
    // Contrôles de la clé : droit, mode, deux sections au moins, poids positifs, même axe.
    interdit(
        ent.cg_definir_cle_a(
            c.etab,
            c.compta,
            COMPTA,
            &cle("surface", "surface", vec![(resto, 3), (ens, 1)]),
            t(9, 21),
        )
        .await,
    );
    invalide(
        ent.cg_definir_cle_a(
            c.etab,
            c.sec,
            SEC,
            &cle("surface", "autre", vec![(resto, 3), (ens, 1)]),
            t(9, 21),
        )
        .await,
    );
    invalide(
        ent.cg_definir_cle_a(
            c.etab,
            c.sec,
            SEC,
            &cle("surface", "surface", vec![(resto, 3)]),
            t(9, 21),
        )
        .await,
    );
    invalide(
        ent.cg_definir_cle_a(
            c.etab,
            c.sec,
            SEC,
            &cle("surface", "surface", vec![(resto, 3), (ens, 0)]),
            t(9, 21),
        )
        .await,
    );
    invalide(
        ent.cg_definir_cle_a(
            c.etab,
            c.sec,
            SEC,
            &cle("surface", "surface", vec![(resto, 3), (sejour.id, 1)]),
            t(9, 21),
        )
        .await,
    );
    let k = ent
        .cg_definir_cle_a(
            c.etab,
            c.sec,
            SEC,
            &cle("surface", "surface", vec![(resto, 3), (ens, 1)]),
            t(9, 21),
        )
        .await
        .unwrap();
    assert_eq!(k.parts.len(), 2);
    // Redéfinir remplace.
    let k2 = ent
        .cg_definir_cle_a(
            c.etab,
            c.sec,
            SEC,
            &cle("surface", "surface", vec![(resto, 3), (ens, 1)]),
            t(9, 22),
        )
        .await
        .unwrap();
    assert_eq!(k2.id, k.id);
    assert_eq!(ent.cg_cles_a(c.etab, c.sec, SEC).await.unwrap().len(), 1);

    // 100,01 € de charge commune, répartis 3/1 : 75,01 et 25,00 (somme exacte).
    let l = |n: &str, dd, cc| LigneOdBody {
        compte_numero: n.into(),
        section_activite_id: None,
        tiers_id: None,
        libelle: None,
        debit_centimes: dd,
        credit_centimes: cc,
        echeance: None,
    };
    let e = ent
        .cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &SaisirOdBody {
                journal_code: None,
                date_ecriture: d(2026, 10, 5),
                date_piece: None,
                piece_ref: Some("F-9".into()),
                libelle: "Énergie".into(),
                lignes: vec![l("606100", 10_001, 0), l("512000", 0, 10_001)],
            },
            t(9, 23),
        )
        .await
        .unwrap();
    let ligne = e
        .lignes
        .iter()
        .find(|x| x.compte_numero == "606100")
        .unwrap()
        .id;
    invalide(
        ent.cg_appliquer_cle_a(c.etab, c.sec, SEC, ligne, "inconnue", t(10, 1))
            .await,
    );
    ent.cg_appliquer_cle_a(c.etab, c.sec, SEC, ligne, "surface", t(10, 1))
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![e.id],
        },
        t(10, 2),
    )
    .await
    .unwrap();
    // Plus de clé sur une ligne validée.
    en_conflit(
        ent.cg_appliquer_cle_a(c.etab, c.sec, SEC, ligne, "surface", t(10, 3))
            .await,
    );

    // Unités d'œuvre et coût de revient : 75,01 € pour 50 repas = 1,50 € (arrondi).
    let unite = |section_id, code: &str, quantite| SaisirUniteBody {
        section_id,
        code: code.into(),
        quantite,
    };
    invalide(
        ent.cg_saisir_unite_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &unite(resto, "kilo", 5),
            t(10, 3),
        )
        .await,
    );
    invalide(
        ent.cg_saisir_unite_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &unite(resto, "repas", 0),
            t(10, 3),
        )
        .await,
    );
    ent.cg_saisir_unite_a(
        c.etab,
        c.sec,
        SEC,
        c.exercice,
        &unite(resto, "repas", 40),
        t(10, 3),
    )
    .await
    .unwrap();
    ent.cg_saisir_unite_a(
        c.etab,
        c.sec,
        SEC,
        c.exercice,
        &unite(resto, "repas", 50),
        t(10, 4),
    )
    .await
    .unwrap();
    let syn = ent
        .cg_synthese_a(c.etab, c.sec, SEC, c.exercice, "activite")
        .await
        .unwrap();
    let r = syn
        .sections
        .iter()
        .find(|x| x.section_code == "restauration")
        .unwrap();
    let en = syn
        .sections
        .iter()
        .find(|x| x.section_code == "enseignement")
        .unwrap();
    assert_eq!((r.charges_centimes, en.charges_centimes), (7_501, 2_500));
    assert_eq!(r.resultat_centimes, -7_501);
    assert_eq!(
        r.couts,
        vec![CoutUniteDto {
            unite: "repas".into(),
            quantite: 50,
            cout_unitaire_centimes: 150
        }]
    );
    assert_eq!(
        (
            syn.charges_non_reparties_centimes,
            syn.produits_non_repartis_centimes
        ),
        (0, 0)
    );
    assert_eq!(
        syn.sections.iter().map(|x| x.charges_centimes).sum::<i64>(),
        10_001,
        "somme analytique = somme comptable"
    );
}

/// CG13b : comptes annuels équilibrés, figés seulement après la clôture, immuables, repris en N-1 par l'exercice suivant.
#[tokio::test]
async fn comptes_annuels_figes_et_n_moins_1() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![a.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();
    assert!(ent
        .cg_etats_annuels_a(c.etab, c.compta, COMPTA, c.exercice)
        .await
        .unwrap()
        .is_none());
    interdit(
        ent.cg_generer_etats_a(c.etab, cast.prof.user_id, "prof", c.exercice, t(9, 15))
            .await,
    );
    let e1 = ent
        .cg_generer_etats_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15))
        .await
        .unwrap();
    assert_eq!(
        (
            e1.version,
            e1.total_actif_centimes,
            e1.total_passif_centimes,
            e1.resultat_centimes
        ),
        (1, 9_000, 9_000, 9_000)
    );
    assert!(e1.lignes.iter().all(|l| l.montant_n1_centimes.is_none()));
    let e2 = ent
        .cg_generer_etats_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16))
        .await
        .unwrap();
    assert_eq!(e2.version, 2);
    // Pas de figeage avant la clôture, ni d'une version qui n'est pas la dernière.
    en_conflit(
        ent.cg_figer_etats_a(c.etab, c.sec, SEC, e2.id, t(9, 17))
            .await,
    );
    let suivant = ent
        .cg_ouvrir_exercice_a(
            c.etab,
            c.sec,
            SEC,
            &OuvrirExerciceBody {
                du: d(2027, 9, 1),
                au: d(2028, 8, 31),
            },
            t(9, 17),
        )
        .await
        .unwrap();
    let ex = ent
        .cg_exercices_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == c.exercice)
        .unwrap();
    for p in &ex.periodes {
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p.id, t(9, 18))
            .await
            .unwrap();
    }
    ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 19))
        .await
        .unwrap();
    en_conflit(
        ent.cg_figer_etats_a(c.etab, c.sec, SEC, e1.id, t(9, 20))
            .await,
    );
    // Une version calculée avant la clôture peut ignorer des écritures : il faut recalculer.
    en_conflit(
        ent.cg_figer_etats_a(c.etab, c.sec, SEC, e2.id, t(9, 20))
            .await,
    );
    let e2 = ent
        .cg_generer_etats_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 20))
        .await
        .unwrap();
    assert_eq!(e2.version, 3);
    let fige = ent
        .cg_figer_etats_a(c.etab, c.sec, SEC, e2.id, t(9, 20))
        .await
        .unwrap();
    assert_eq!(fige.etat, "fige");
    en_conflit(
        ent.cg_figer_etats_a(c.etab, c.sec, SEC, e2.id, t(9, 21))
            .await,
    );
    en_conflit(
        ent.cg_generer_etats_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 21))
            .await,
    );
    assert_eq!(
        ent.cg_etats_annuels_a(c.etab, c.compta, COMPTA, c.exercice)
            .await
            .unwrap()
            .unwrap()
            .id,
        e2.id
    );
    // Immuable en base.
    let m = sql_echoue(
        &ent,
        &format!(
            "UPDATE ent_cg_etat_annuel_ligne SET montant_centimes = 1 WHERE etat_id = '{}'",
            e2.id
        ),
    )
    .await;
    assert!(m.contains("figés"), "{m}");
    let m = sql_echoue(
        &ent,
        &format!("DELETE FROM ent_cg_etat_annuel WHERE id = '{}'", e2.id),
    )
    .await;
    assert!(m.contains("figés"), "{m}");
    // L'exercice suivant : à-nouveaux validés, ses comptes reprennent N-1 tel quel.
    let n = ent
        .cg_generer_etats_a(c.etab, c.compta, COMPTA, suivant.id, t(9, 22))
        .await
        .unwrap();
    let creances = n.lignes.iter().find(|l| l.code == "creances").unwrap();
    assert_eq!(
        (creances.montant_centimes, creances.montant_n1_centimes),
        (9_000, Some(9_000))
    );
    let prod = n.lignes.iter().find(|l| l.code == "produits_70");
    assert!(
        prod.is_none(),
        "aucun produit dans l'exercice suivant : le poste de gestion n'existe pas"
    );
    let m = sql_echoue(&ent, &format!("UPDATE ent_cg_etat_annuel_ligne SET etat_id = '{}', ordre = ordre + 100 WHERE etat_id = '{}'", n.id, e2.id)).await;
    assert!(m.contains("figés"), "{m}");
}

/// CG8b : un export FEC conservé a un numéro continu par exercice, se relit à l'identique, ne s'altère ni ne se supprime en base,
/// s'annule avec motif ; le droit `comptabilite.exporter` est exigé partout.
#[tokio::test]
async fn fec_conserve_numero_identique_annulation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.compta, &["comptabilite.exporter"]).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![a.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();

    assert!(matches!(
        ent.cg_fec_enregistrer_a(c.etab, c.sec, SEC, c.exercice, t(9, 15))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.cg_fec_liste_a(c.etab, c.sec, SEC, c.exercice).await,
        Err(EntDbError::Forbidden)
    ));
    invalide(
        ent.cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, Uuid::new_v4(), t(9, 15))
            .await,
    );

    let un = ent
        .cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 15))
        .await
        .unwrap();
    let deux = ent
        .cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 16))
        .await
        .unwrap();
    assert_eq!((un.numero, deux.numero), (1, 2));
    assert_eq!(un.empreinte, deux.empreinte, "même base, même fichier");
    assert_eq!(un.nb_anomalies, 0);
    // Nouvelle écriture validée : le fichier change, la copie conservée non.
    let b = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 4_550, 0),
            false,
            t(9, 17),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![b.id],
        },
        t(9, 18),
    )
    .await
    .unwrap();
    let trois = ent
        .cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 19))
        .await
        .unwrap();
    assert_eq!(trois.numero, 3);
    assert_ne!(trois.empreinte, un.empreinte);
    let relu = ent
        .cg_fec_telecharger_a(c.etab, c.compta, COMPTA, un.id, t(9, 20))
        .await
        .unwrap();
    assert_eq!(relu.export.empreinte, un.empreinte);
    assert_eq!(
        relu.contenu.lines().count(),
        4,
        "en-tête et les trois lignes (client, produit, réduction) de la première écriture"
    );
    let liste = ent
        .cg_fec_liste_a(c.etab, c.compta, COMPTA, c.exercice)
        .await
        .unwrap();
    assert_eq!(
        liste.iter().map(|e| e.numero).collect::<Vec<_>>(),
        vec![3, 2, 1]
    );

    // Immuabilité en base : contenu, suppression refusés ; seule l'annulation passe.
    let m = sql_echoue(
        &ent,
        &format!("UPDATE ent_cg_fec SET contenu = 'x' WHERE id = '{}'", un.id),
    )
    .await;
    assert!(m.contains("FEC"), "{m}");
    let m = sql_echoue(
        &ent,
        &format!("DELETE FROM ent_cg_fec WHERE id = '{}'", un.id),
    )
    .await;
    assert!(m.contains("FEC"), "{m}");
    // Une altération qui contournerait la garde est détectée à la relecture.
    {
        let mut cx = ent.pool_verif().acquire().await.unwrap();
        sqlx::query("SET session_replication_role = replica")
            .execute(&mut *cx)
            .await
            .unwrap();
        sqlx::query("UPDATE ent_cg_fec SET contenu = contenu || 'x' WHERE id = $1")
            .bind(deux.id)
            .execute(&mut *cx)
            .await
            .unwrap();
        sqlx::query("SET session_replication_role = DEFAULT")
            .execute(&mut *cx)
            .await
            .unwrap();
    }
    en_conflit(
        ent.cg_fec_telecharger_a(c.etab, c.compta, COMPTA, deux.id, t(9, 21))
            .await,
    );

    // Annulation : motif exigé, une seule fois ; l'export reste consultable.
    invalide(
        ent.cg_fec_annuler_a(c.etab, c.compta, COMPTA, un.id, "  ", t(9, 22))
            .await,
    );
    let annule = ent
        .cg_fec_annuler_a(c.etab, c.compta, COMPTA, un.id, "export de test", t(9, 22))
        .await
        .unwrap();
    assert_eq!(annule.annule_motif.as_deref(), Some("export de test"));
    en_conflit(
        ent.cg_fec_annuler_a(c.etab, c.compta, COMPTA, un.id, "encore", t(9, 23))
            .await,
    );
    ent.cg_fec_telecharger_a(c.etab, c.compta, COMPTA, un.id, t(10, 1))
        .await
        .unwrap();
    let quatre = ent
        .cg_fec_enregistrer_a(c.etab, c.compta, COMPTA, c.exercice, t(10, 2))
        .await
        .unwrap();
    assert_eq!(
        quatre.numero, 4,
        "la numérotation reste continue après une annulation"
    );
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
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    // Axes livrés.
    let axes = ent.cg_axes_a(c.etab, c.sec, SEC).await.unwrap();
    assert_eq!(
        axes.iter().map(|a| a.code.as_str()).collect::<Vec<_>>(),
        vec!["activite", "pole", "sejour", "site"]
    );
    let activite = axes.iter().find(|a| a.code == "activite").unwrap();
    assert_eq!(activite.sections.len(), 8);
    let section = |code: &str| {
        activite
            .sections
            .iter()
            .find(|s| s.code == code)
            .unwrap()
            .id
    };
    let (resto, enseignement) = (section("restauration"), section("enseignement"));
    assert!(matches!(
        ent.cg_axes_a(c.etab, cast.prof.user_id, "prof").await,
        Err(EntDbError::Forbidden)
    ));

    // Sections ajoutées : jamais d'axe ; code et libellé contrôlés ; doublon refusé.
    let sejour = ent
        .cg_creer_section_a(
            c.etab,
            c.sec,
            SEC,
            &CreerSectionBody {
                axe_code: "sejour".into(),
                code: "rome_2027".into(),
                libelle: "Voyage à Rome".into(),
            },
            t(9, 20),
        )
        .await
        .unwrap();
    en_conflit(
        ent.cg_creer_section_a(
            c.etab,
            c.sec,
            SEC,
            &CreerSectionBody {
                axe_code: "sejour".into(),
                code: "rome_2027".into(),
                libelle: "x".into(),
            },
            t(9, 20),
        )
        .await,
    );
    invalide(
        ent.cg_creer_section_a(
            c.etab,
            c.sec,
            SEC,
            &CreerSectionBody {
                axe_code: "libre".into(),
                code: "abc".into(),
                libelle: "x".into(),
            },
            t(9, 20),
        )
        .await,
    );
    invalide(
        ent.cg_creer_section_a(
            c.etab,
            c.sec,
            SEC,
            &CreerSectionBody {
                axe_code: "site".into(),
                code: "A B".into(),
                libelle: "x".into(),
            },
            t(9, 20),
        )
        .await,
    );

    // Une opération diverse de 100 € de charge, portée tout entière sur la restauration.
    let l = |n: &str, dd, cc, s| LigneOdBody {
        compte_numero: n.into(),
        section_activite_id: s,
        tiers_id: None,
        libelle: None,
        debit_centimes: dd,
        credit_centimes: cc,
        echeance: None,
    };
    let od = |lignes| SaisirOdBody {
        journal_code: None,
        date_ecriture: d(2026, 10, 5),
        date_piece: None,
        piece_ref: Some("F-1".into()),
        libelle: "Denrées".into(),
        lignes,
    };
    let e = ent
        .cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &od(vec![
                l("606100", 10_000, 0, Some(resto)),
                l("512000", 0, 10_000, None),
            ]),
            t(9, 21),
        )
        .await
        .unwrap();
    // Une section sur un compte de bilan est refusée.
    invalide(
        ent.cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &od(vec![
                l("606100", 500, 0, None),
                l("512000", 0, 500, Some(resto)),
            ]),
            t(9, 21),
        )
        .await,
    );
    // Répartition en deux parts (60 / 40), puis tentative partielle : refusée.
    let ligne = e
        .lignes
        .iter()
        .find(|x| x.compte_numero == "606100")
        .unwrap()
        .id;
    let parts = |a, b| RepartirLigneBody {
        parts: vec![
            PartAnalytiqueBody {
                section_id: resto,
                montant_centimes: a,
            },
            PartAnalytiqueBody {
                section_id: enseignement,
                montant_centimes: b,
            },
        ],
    };
    invalide(
        ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &parts(6_000, 3_000), t(9, 22))
            .await,
    );
    ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &parts(6_000, 4_000), t(9, 22))
        .await
        .unwrap();
    // Deux axes différents dans une même répartition : refusé.
    invalide(
        ent.cg_repartir_ligne_a(
            c.etab,
            c.sec,
            SEC,
            ligne,
            &RepartirLigneBody {
                parts: vec![
                    PartAnalytiqueBody {
                        section_id: resto,
                        montant_centimes: 5_000,
                    },
                    PartAnalytiqueBody {
                        section_id: sejour.id,
                        montant_centimes: 5_000,
                    },
                ],
            },
            t(9, 22),
        )
        .await,
    );
    // Un second axe (séjour) à 100 % s'ajoute sans toucher à l'activité.
    ent.cg_repartir_ligne_a(
        c.etab,
        c.sec,
        SEC,
        ligne,
        &RepartirLigneBody {
            parts: vec![PartAnalytiqueBody {
                section_id: sejour.id,
                montant_centimes: 10_000,
            }],
        },
        t(9, 22),
    )
    .await
    .unwrap();
    // Ligne de bilan : refusée.
    let banque = e
        .lignes
        .iter()
        .find(|x| x.compte_numero == "512000")
        .unwrap()
        .id;
    invalide(
        ent.cg_repartir_ligne_a(
            c.etab,
            c.sec,
            SEC,
            banque,
            &RepartirLigneBody {
                parts: vec![PartAnalytiqueBody {
                    section_id: resto,
                    montant_centimes: 10_000,
                }],
            },
            t(9, 22),
        )
        .await,
    );

    // Validation par une autre personne ; ensuite, la répartition est immuable.
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![e.id],
        },
        t(9, 23),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_repartir_ligne_a(c.etab, c.sec, SEC, ligne, &parts(5_000, 5_000), t(10, 0))
            .await,
    );
    assert!(
        sqlx::query("DELETE FROM ent_cg_ecriture_analytique WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Réalisé : 60 € en restauration, 40 € en enseignement ; rien de non réparti sur l'axe activité.
    let r = ent
        .cg_realise_a(c.etab, c.compta, COMPTA, c.exercice, "activite")
        .await
        .unwrap();
    let ligne_r = |code: &str| r.sections.iter().find(|s| s.section_code == code).unwrap();
    assert_eq!(
        (
            ligne_r("restauration").charges_centimes,
            ligne_r("enseignement").charges_centimes
        ),
        (6_000, 4_000)
    );
    assert_eq!(ligne_r("internat").charges_centimes, 0);
    assert_eq!(
        (
            r.charges_non_reparties_centimes,
            r.produits_non_repartis_centimes
        ),
        (0, 0)
    );
    // Sur l'axe pôle, tout reste à répartir.
    let p = ent
        .cg_realise_a(c.etab, c.compta, COMPTA, c.exercice, "pole")
        .await
        .unwrap();
    assert_eq!(p.charges_non_reparties_centimes, 10_000);
    invalide(
        ent.cg_realise_a(c.etab, c.compta, COMPTA, c.exercice, "libre")
            .await,
    );

    // Une validation dont la répartition est partielle est refusée (tout ou rien).
    let e2 = ent
        .cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &od(vec![
                l("606100", 1_000, 0, None),
                l("512000", 0, 1_000, None),
            ]),
            t(10, 1),
        )
        .await
        .unwrap();
    let l2 = e2
        .lignes
        .iter()
        .find(|x| x.compte_numero == "606100")
        .unwrap()
        .id;
    sqlx::query("INSERT INTO ent_cg_ecriture_analytique (id, etablissement_id, ligne_id, section_id, montant_centimes) VALUES ($1, $2, $3, $4, 400)")
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(l2)
        .bind(resto)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    invalide(
        ent.cg_valider_a(
            c.etab,
            c.compta,
            COMPTA,
            &ValiderBody {
                ecriture_ids: vec![e2.id],
            },
            t(10, 2),
        )
        .await,
    );
}

/// Budget en versions (§10, migration 2966) : brouillon, lignes sur comptes 6 et 7, proposition, vote par une autre personne, version
/// figée, décision modificative, suivi voté / réalisé / disponible avec alerte à 80 %.
#[tokio::test]
async fn budget_versions_vote_et_suivi() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["budget.preparer"]).await;
    donner(&ent, c.etab, c.compta, &["budget.voter"]).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 9_000, 1_000),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    let b = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 4_550, 0),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![a.id, b.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();

    // Droits : voter ne permet pas de préparer ; un professeur n'a rien.
    let corps = CreerBudgetBody {
        exercice_id: c.exercice,
        libelle: "Budget 2026-2027".into(),
        partir_du_realise_precedent: false,
    };
    assert!(matches!(
        ent.cg_creer_budget_a(c.etab, c.compta, COMPTA, &corps, t(9, 15))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.cg_budgets_a(c.etab, cast.prof.user_id, "prof", c.exercice)
            .await,
        Err(EntDbError::Forbidden)
    ));
    invalide(
        ent.cg_creer_budget_a(
            c.etab,
            c.sec,
            SEC,
            &CreerBudgetBody {
                libelle: " ".into(),
                ..corps.clone()
            },
            t(9, 15),
        )
        .await,
    );
    invalide(
        ent.cg_creer_budget_a(
            c.etab,
            c.sec,
            SEC,
            &CreerBudgetBody {
                exercice_id: Uuid::new_v4(),
                ..corps.clone()
            },
            t(9, 15),
        )
        .await,
    );

    let v1 = ent
        .cg_creer_budget_a(c.etab, c.sec, SEC, &corps, t(9, 15))
        .await
        .unwrap();
    assert_eq!(
        (v1.version, v1.nature.as_str(), v1.etat.as_str()),
        (1, "initial", "brouillon")
    );
    // Une seule version en cours par exercice.
    en_conflit(
        ent.cg_creer_budget_a(c.etab, c.sec, SEC, &corps, t(9, 15))
            .await,
    );
    let ligne = |num: &str, m: i64| LigneBudgetBody {
        compte_numero: num.into(),
        montant_centimes: m,
        commentaire: None,
    };
    invalide(
        ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("512000", 5_000), t(9, 16))
            .await,
    );
    invalide(
        ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("706100", -1), t(9, 16))
            .await,
    );
    invalide(
        ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("999999", 1), t(9, 16))
            .await,
    );
    // Un budget sans ligne ne se propose pas.
    invalide(
        ent.cg_budget_proposer_a(c.etab, c.sec, SEC, v1.id, t(9, 16))
            .await,
    );
    ent.cg_budget_ligne_a(
        c.etab,
        c.sec,
        SEC,
        v1.id,
        &ligne("706100", 16_000),
        t(9, 16),
    )
    .await
    .unwrap();
    ent.cg_budget_ligne_a(
        c.etab,
        c.sec,
        SEC,
        v1.id,
        &ligne("606100", 100_000),
        t(9, 16),
    )
    .await
    .unwrap();
    // Écraser un montant ne crée pas de doublon ; 0 retire la ligne.
    ent.cg_budget_ligne_a(
        c.etab,
        c.sec,
        SEC,
        v1.id,
        &ligne("706100", 17_000),
        t(9, 16),
    )
    .await
    .unwrap();
    ent.cg_budget_ligne_a(
        c.etab,
        c.sec,
        SEC,
        v1.id,
        &ligne("706100", 16_000),
        t(9, 16),
    )
    .await
    .unwrap();
    let det = ent
        .cg_budget_detail_a(c.etab, c.sec, SEC, v1.id)
        .await
        .unwrap();
    assert_eq!(det.lignes.len(), 2);
    assert_eq!(
        (
            det.budget.total_charges_centimes,
            det.budget.total_produits_centimes
        ),
        (100_000, 16_000)
    );

    // Proposé : lignes figées ; renvoyé en brouillon, elles se rouvrent.
    ent.cg_budget_proposer_a(c.etab, c.sec, SEC, v1.id, t(9, 17))
        .await
        .unwrap();
    en_conflit(
        ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("706100", 1), t(9, 17))
            .await,
    );
    en_conflit(
        ent.cg_budget_supprimer_a(c.etab, c.sec, SEC, v1.id, t(9, 17))
            .await,
    );
    ent.cg_budget_renvoyer_a(c.etab, c.sec, SEC, v1.id, t(9, 17))
        .await
        .unwrap();
    ent.cg_budget_ligne_a(
        c.etab,
        c.sec,
        SEC,
        v1.id,
        &ligne("606100", 120_000),
        t(9, 17),
    )
    .await
    .unwrap();
    // Un brouillon ne se vote pas ; le vote exige le droit, une instance et une date passée.
    let vote = VoterBudgetBody {
        date_vote: d(2026, 12, 9),
        instance: "Conseil d'administration".into(),
        deliberation_ref: Some("CA-2026-12".into()),
    };
    en_conflit(
        ent.cg_budget_voter_a(c.etab, c.compta, COMPTA, v1.id, &vote, t(9, 18))
            .await,
    );
    ent.cg_budget_proposer_a(c.etab, c.sec, SEC, v1.id, t(9, 18))
        .await
        .unwrap();
    assert!(matches!(
        ent.cg_budget_voter_a(c.etab, c.sec, SEC, v1.id, &vote, t(9, 18))
            .await,
        Err(EntDbError::Forbidden)
    ));
    invalide(
        ent.cg_budget_voter_a(
            c.etab,
            c.compta,
            COMPTA,
            v1.id,
            &VoterBudgetBody {
                date_vote: d(2026, 12, 20),
                ..vote.clone()
            },
            t(9, 18),
        )
        .await,
    );
    invalide(
        ent.cg_budget_voter_a(
            c.etab,
            c.compta,
            COMPTA,
            v1.id,
            &VoterBudgetBody {
                instance: "  ".into(),
                ..vote.clone()
            },
            t(9, 18),
        )
        .await,
    );
    let v = ent
        .cg_budget_voter_a(c.etab, c.compta, COMPTA, v1.id, &vote, t(9, 18))
        .await
        .unwrap();
    assert_eq!(
        (v.etat.as_str(), v.date_vote),
        ("vote", Some(d(2026, 12, 9)))
    );
    // Version votée figée, y compris contre le SQL direct (garde de base).
    en_conflit(
        ent.cg_budget_ligne_a(c.etab, c.sec, SEC, v1.id, &ligne("706100", 1), t(9, 19))
            .await,
    );
    assert!(sqlx::query("UPDATE ent_cg_budget_ligne SET montant_centimes = 1 WHERE etablissement_id = $1 AND budget_id = $2")
        .bind(c.etab)
        .bind(v1.id)
        .execute(ent.pool_verif())
        .await
        .is_err());

    // Suivi : 706100 voté 160 €, réalisé 145,50 € = 90 % : alerte à 80 % ; 606100 voté et non réalisé.
    let suivi = ent
        .cg_budget_suivi_a(c.etab, c.sec, SEC, c.exercice)
        .await
        .unwrap();
    assert_eq!(suivi.budget.as_ref().map(|x| x.version), Some(1));
    let l = suivi
        .lignes
        .iter()
        .find(|l| l.compte_numero == "706100")
        .unwrap();
    assert_eq!(
        (l.vote_centimes, l.realise_centimes, l.disponible_centimes),
        (16_000, 14_550, 1_450)
    );
    assert_eq!(
        (l.taux_pour_cent, l.niveau.as_str()),
        (Some(90), "alerte_80")
    );
    let l = suivi
        .lignes
        .iter()
        .find(|l| l.compte_numero == "606100")
        .unwrap();
    assert_eq!((l.realise_centimes, l.niveau.as_str()), (0, "ok"));
    // Le rabais (709000) n'a pas de ligne votée : réalisé négatif, jamais « hors budget ».
    assert!(suivi
        .lignes
        .iter()
        .any(|l| l.compte_numero == "709000" && l.realise_centimes == -1_000));

    // Décision modificative : copie de la version votée, une seule à la fois, l'ancienne reste le budget courant.
    let v2 = ent
        .cg_creer_budget_a(
            c.etab,
            c.sec,
            SEC,
            &CreerBudgetBody {
                libelle: "DM 1".into(),
                ..corps.clone()
            },
            t(9, 20),
        )
        .await
        .unwrap();
    assert_eq!(
        (v2.version, v2.nature.as_str(), v2.total_charges_centimes),
        (2, "rectificatif", 120_000)
    );
    en_conflit(
        ent.cg_creer_budget_a(c.etab, c.sec, SEC, &corps, t(9, 20))
            .await,
    );
    assert_eq!(
        ent.cg_budget_suivi_a(c.etab, c.sec, SEC, c.exercice)
            .await
            .unwrap()
            .budget
            .map(|x| x.version),
        Some(1)
    );
    ent.cg_budget_supprimer_a(c.etab, c.sec, SEC, v2.id, t(9, 20))
        .await
        .unwrap();
    assert_eq!(
        ent.cg_budgets_a(c.etab, c.sec, SEC, c.exercice)
            .await
            .unwrap()
            .len(),
        1
    );
    // Journal des gestes en ajout seul.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action LIKE 'budget\\_%'")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(n >= 12, "{n}");
}

// ── Trésorerie (CG7b, migration 2973) ──────────────────────────────────────────────────────────────────────────

const IBAN_TEST: &str = "FR14 2004 1010 0505 0001 3M02 606";

fn lod(n: &str, dd: i64, cc: i64) -> LigneOdBody {
    LigneOdBody {
        compte_numero: n.into(),
        section_activite_id: None,
        tiers_id: None,
        libelle: None,
        debit_centimes: dd,
        credit_centimes: cc,
        echeance: None,
    }
}

/// Écriture saisie par le secrétariat et validée par la comptabilité (R-CG23).
async fn od_validee(
    ent: &PgEnt,
    c: &Cg,
    date: NaiveDate,
    piece: &str,
    lignes: Vec<LigneOdBody>,
) -> EcritureDto {
    let e = ent
        .cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &SaisirOdBody {
                journal_code: None,
                date_ecriture: date,
                date_piece: None,
                piece_ref: Some(piece.into()),
                libelle: format!("Opération {piece}"),
                lignes,
            },
            t(9, 13),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![e.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();
    e
}

async fn banque(ent: &PgEnt, c: &Cg, depart: i64) -> CompteBancaireDto {
    ent.cg_creer_compte_bancaire_a(
        c.etab,
        c.sec,
        SEC,
        &CreerCompteBancaireBody {
            libelle: "Compte courant".into(),
            compte_numero: "512000".into(),
            iban: IBAN_TEST.into(),
            bic: Some("agrifrpp".into()),
            date_depart: d(2026, 10, 1),
            solde_depart_centimes: depart,
        },
        t(9, 10),
    )
    .await
    .unwrap()
}

async fn mouvement_du(ent: &PgEnt, c: &Cg, compte: Uuid, montant: i64) -> MouvementBancaireDto {
    ent.cg_mouvements_a(c.etab, c.sec, SEC, compte, None)
        .await
        .unwrap()
        .into_iter()
        .find(|m| m.montant_centimes == montant)
        .unwrap()
}

/// Comptes, relevés idempotents, rapprochement automatique puis manuel, état mensuel signé, droits.
#[tokio::test]
async fn tresorerie_releves_rapprochement_et_etat_signe() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["tresorerie.gerer"]).await;
    donner(&ent, c.etab, c.compta, &["tresorerie.signer"]).await;

    // Droits : le professeur n'a rien ; la signature seule ouvre la lecture mais pas la gestion.
    assert!(matches!(
        ent.cg_comptes_bancaires_a(c.etab, cast.prof.user_id, "prof")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .cg_comptes_bancaires_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        ent.cg_rapprocher_auto_a(c.etab, c.compta, COMPTA, Uuid::new_v4(), t(9, 15))
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Compte bancaire : IBAN valide, jamais en clair, un compte 512, une seule banque par compte.
    let corps = CreerCompteBancaireBody {
        libelle: "Compte courant".into(),
        compte_numero: "512000".into(),
        iban: IBAN_TEST.into(),
        bic: None,
        date_depart: d(2026, 10, 1),
        solde_depart_centimes: 100_000,
    };
    invalide(
        ent.cg_creer_compte_bancaire_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCompteBancaireBody {
                iban: "FR1420041010050500013M02607".into(),
                ..corps.clone()
            },
            t(9, 10),
        )
        .await,
    );
    invalide(
        ent.cg_creer_compte_bancaire_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCompteBancaireBody {
                compte_numero: "706100".into(),
                ..corps.clone()
            },
            t(9, 10),
        )
        .await,
    );
    invalide(
        ent.cg_creer_compte_bancaire_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCompteBancaireBody {
                bic: Some("x".into()),
                ..corps.clone()
            },
            t(9, 10),
        )
        .await,
    );
    let b = banque(&ent, &c, 100_000).await;
    assert!(
        !b.iban_masque.contains("20041010")
            && b.iban_masque.starts_with("FR14")
            && b.iban_masque.ends_with("2606"),
        "{}",
        b.iban_masque
    );
    assert_eq!(b.bic.as_deref(), Some("AGRIFRPP"));
    en_conflit(
        ent.cg_creer_compte_bancaire_a(c.etab, c.sec, SEC, &corps, t(9, 10))
            .await,
    );
    let clair: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_compte_bancaire WHERE iban_masque LIKE '%00505000%' OR iban_empreinte LIKE 'FR%'")
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(clair, 0);

    // Écritures de la comptabilité : trois encaissements, un décaissement, deux jumeaux, un chèque en transit.
    let e1 = od_validee(
        &ent,
        &c,
        d(2026, 10, 5),
        "REF123",
        vec![lod("512000", 12_050, 0), lod("706100", 0, 12_050)],
    )
    .await;
    let e2 = od_validee(
        &ent,
        &c,
        d(2026, 10, 10),
        "P2",
        vec![lod("512000", 80_00, 0), lod("706100", 0, 80_00)],
    )
    .await;
    let _e3 = od_validee(
        &ent,
        &c,
        d(2026, 10, 12),
        "P3",
        vec![lod("606100", 40_00, 0), lod("512000", 0, 40_00)],
    )
    .await;
    let e4 = od_validee(
        &ent,
        &c,
        d(2026, 10, 20),
        "P4",
        vec![lod("512000", 50_00, 0), lod("706100", 0, 50_00)],
    )
    .await;
    let e5 = od_validee(
        &ent,
        &c,
        d(2026, 10, 20),
        "P5",
        vec![lod("512000", 50_00, 0), lod("706100", 0, 50_00)],
    )
    .await;
    let e6 = od_validee(
        &ent,
        &c,
        d(2026, 10, 28),
        "P6",
        vec![lod("512000", 33_00, 0), lod("706100", 0, 33_00)],
    )
    .await;
    let ligne512 = |e: &EcritureDto| {
        e.lignes
            .iter()
            .find(|l| l.compte_numero == "512000")
            .unwrap()
            .id
    };
    assert_eq!(
        ent.cg_comptes_bancaires_a(c.etab, c.sec, SEC)
            .await
            .unwrap()[0]
            .solde_comptable_centimes,
        100_000 + 29_350
    );

    // Relevé CSV : fichier illisible refusé ; solde final incohérent refusé ; avant le point de départ écarté.
    let csv = "#solde_initial;1000,00\n2026-09-15;ANCIEN SOLDE;10,00\n2026-10-05;VIR DUPONT;120,50;REF123\n2026-10-11;Virement Lea;80,00\n\
               2026-10-12;PRLV EDF;-40,00\n2026-10-20;VIR X;50,00\n2026-10-25;FRAIS;-5,00\n2026-10-31;INTERETS;1,00\n#solde_final;1216,50\n";
    let imp = |contenu: &str| {
        let ent = &ent;
        let corps = ImporterReleveBody {
            format: "csv".into(),
            contenu: contenu.to_string(),
        };
        let (etab, sec, id) = (c.etab, c.sec, b.id);
        async move {
            ent.cg_importer_releve_a(etab, sec, SEC, id, &corps, t(9, 16))
                .await
        }
    };
    invalide(imp("2026-10-05;x;abc").await);
    invalide(imp(&csv.replace("1216,50", "1217,50")).await);
    invalide(
        ent.cg_importer_releve_a(
            c.etab,
            c.sec,
            SEC,
            b.id,
            &ImporterReleveBody {
                format: "pdf".into(),
                contenu: "x".into(),
            },
            t(9, 16),
        )
        .await,
    );
    let r = imp(csv).await.unwrap();
    assert_eq!(
        (
            r.nb_mouvements,
            r.nb_nouveaux,
            r.nb_avant_depart,
            r.deja_importe
        ),
        (7, 6, 1, false)
    );
    // Même fichier : idempotent. Fichier qui recouvre : seul le nouveau mouvement entre.
    let r2 = imp(csv).await.unwrap();
    assert!(r2.deja_importe && r2.nb_nouveaux == 0);
    let recouvre = "#solde_initial;1000,00\n2026-10-31;INTERETS;1,00\n2026-11-02;PRLV ASSURANCE;-20,00\n#solde_final;981,00\n";
    let r3 = imp(recouvre).await.unwrap();
    assert_eq!(
        (r3.nb_mouvements, r3.nb_nouveaux),
        (2, 1),
        "l'opération du 31/10 déjà connue n'entre pas deux fois"
    );
    let tous = ent
        .cg_mouvements_a(c.etab, c.sec, SEC, b.id, None)
        .await
        .unwrap();
    assert_eq!(tous.len(), 7);
    assert_eq!(
        tous.iter().filter(|m| m.libelle == "INTERETS").count(),
        1,
        "le mouvement du 31/10 n'entre qu'une fois"
    );
    assert_eq!(
        ent.cg_comptes_bancaires_a(c.etab, c.sec, SEC)
            .await
            .unwrap()[0]
            .nb_a_rapprocher,
        7
    );
    invalide(
        ent.cg_mouvements_a(c.etab, c.sec, SEC, b.id, Some("zzz"))
            .await,
    );

    // Rapprochement automatique : même montant et même jour (référence) retenus ; le jumeau, l'écart d'un jour, l'inconnu restent.
    let auto = ent
        .cg_rapprocher_auto_a(c.etab, c.sec, SEC, b.id, t(9, 17))
        .await
        .unwrap();
    assert_eq!(
        (auto.rapproches, auto.ambigus, auto.sans_candidat),
        (2, 2, 3),
        "{auto:?}"
    );
    let m120 = mouvement_du(&ent, &c, b.id, 12_050).await;
    assert_eq!(m120.etat, "rapproche");
    assert_eq!(mouvement_du(&ent, &c, b.id, -40_00).await.etat, "rapproche");
    // Rejouer ne change rien ; un mouvement rapproché ne se rapproche pas deux fois.
    assert_eq!(
        ent.cg_rapprocher_auto_a(c.etab, c.sec, SEC, b.id, t(9, 17))
            .await
            .unwrap()
            .rapproches,
        0
    );
    en_conflit(
        ent.cg_rapprocher_a(
            c.etab,
            c.sec,
            SEC,
            m120.id,
            &RapprocherBody {
                ligne_ids: vec![ligne512(&e1)],
            },
            t(9, 18),
        )
        .await,
    );
    en_conflit(
        ent.cg_ignorer_mouvement_a(
            c.etab,
            c.sec,
            SEC,
            m120.id,
            &MotifTresorerieBody { motif: "x".into() },
            t(9, 18),
        )
        .await,
    );

    // Manuel : candidats classés par score ; mauvais montant, ligne déjà prise ou doublon de ligne refusés.
    let m80 = mouvement_du(&ent, &c, b.id, 80_00).await;
    let cand = ent
        .cg_candidats_a(c.etab, c.sec, SEC, m80.id)
        .await
        .unwrap();
    assert_eq!(
        (cand.len(), cand[0].ligne_id, cand[0].score),
        (1, ligne512(&e2), 82)
    );
    invalide(
        ent.cg_rapprocher_a(
            c.etab,
            c.sec,
            SEC,
            m80.id,
            &RapprocherBody {
                ligne_ids: vec![ligne512(&e6)],
            },
            t(9, 18),
        )
        .await,
    );
    invalide(
        ent.cg_rapprocher_a(
            c.etab,
            c.sec,
            SEC,
            m80.id,
            &RapprocherBody { ligne_ids: vec![] },
            t(9, 18),
        )
        .await,
    );
    invalide(
        ent.cg_rapprocher_a(
            c.etab,
            c.sec,
            SEC,
            m80.id,
            &RapprocherBody {
                ligne_ids: vec![ligne512(&e2), ligne512(&e2)],
            },
            t(9, 18),
        )
        .await,
    );
    invalide(
        ent.cg_rapprocher_a(
            c.etab,
            c.sec,
            SEC,
            m80.id,
            &RapprocherBody {
                ligne_ids: vec![ligne512(&e1)],
            },
            t(9, 18),
        )
        .await,
    );
    assert_eq!(
        ent.cg_rapprocher_a(
            c.etab,
            c.sec,
            SEC,
            m80.id,
            &RapprocherBody {
                ligne_ids: vec![ligne512(&e2)]
            },
            t(9, 18)
        )
        .await
        .unwrap()
        .etat,
        "rapproche"
    );
    let m50 = mouvement_du(&ent, &c, b.id, 50_00).await;
    assert_eq!(
        ent.cg_candidats_a(c.etab, c.sec, SEC, m50.id)
            .await
            .unwrap()
            .len(),
        2
    );
    invalide(
        ent.cg_rapprocher_a(
            c.etab,
            c.sec,
            SEC,
            m50.id,
            &RapprocherBody {
                ligne_ids: vec![ligne512(&e4), ligne512(&e5)],
            },
            t(9, 18),
        )
        .await,
    );
    ent.cg_rapprocher_a(
        c.etab,
        c.sec,
        SEC,
        m50.id,
        &RapprocherBody {
            ligne_ids: vec![ligne512(&e4)],
        },
        t(9, 18),
    )
    .await
    .unwrap();
    let a_pointer = ent
        .cg_lignes_a_pointer_a(c.etab, c.sec, SEC, b.id)
        .await
        .unwrap();
    assert_eq!(
        a_pointer.iter().map(|l| l.montant_centimes).sum::<i64>(),
        50_00 + 33_00
    );
    // Le frais et les intérêts : écartés avec motif, ou laissés en attente.
    let frais = mouvement_du(&ent, &c, b.id, -5_00).await;
    invalide(
        ent.cg_ignorer_mouvement_a(
            c.etab,
            c.sec,
            SEC,
            frais.id,
            &MotifTresorerieBody { motif: " ".into() },
            t(9, 18),
        )
        .await,
    );
    assert_eq!(
        ent.cg_ignorer_mouvement_a(
            c.etab,
            c.sec,
            SEC,
            frais.id,
            &MotifTresorerieBody {
                motif: "frais comptés par OD du comptable".into()
            },
            t(9, 18)
        )
        .await
        .unwrap()
        .etat,
        "ignore"
    );
    assert_eq!(
        ent.cg_rouvrir_mouvement_a(c.etab, c.sec, SEC, frais.id, t(9, 18))
            .await
            .unwrap()
            .etat,
        "a_rapprocher"
    );
    en_conflit(
        ent.cg_rouvrir_mouvement_a(c.etab, c.sec, SEC, frais.id, t(9, 18))
            .await,
    );

    // État mensuel d'octobre : mois non terminé, trou de relevés, puis préparation (écart nul) et signature par un tiers.
    let mois = |y, m| PreparerEtatBody { mois: d(y, m, 1) };
    invalide(
        ent.cg_preparer_etat_a(
            c.etab,
            c.sec,
            SEC,
            b.id,
            &PreparerEtatBody {
                mois: d(2026, 10, 2),
            },
            t(9, 19),
        )
        .await,
    );
    en_conflit(
        ent.cg_preparer_etat_a(c.etab, c.sec, SEC, b.id, &mois(2026, 12), t(9, 19))
            .await,
    );
    en_conflit(
        ent.cg_preparer_etat_a(c.etab, c.sec, SEC, b.id, &mois(2026, 11), t(9, 19))
            .await,
    );
    let etat = ent
        .cg_preparer_etat_a(c.etab, c.sec, SEC, b.id, &mois(2026, 10), t(9, 19))
        .await
        .unwrap();
    assert_eq!(etat.etat, "prepare");
    assert_eq!(
        etat.solde_releve_centimes,
        100_000 + 12_050 + 8_000 - 4_000 + 5000 - 500 + 100
    );
    assert_eq!(etat.solde_comptable_centimes, 100_000 + 29_350);
    assert_eq!(
        (
            etat.nb_mouvements_en_attente,
            etat.mouvements_en_attente_centimes
        ),
        (2, -4_00)
    );
    assert_eq!(
        (
            etat.nb_ecritures_en_attente,
            etat.ecritures_en_attente_centimes
        ),
        (2, 50_00 + 33_00)
    );
    assert_eq!(etat.ecart_inexplique_centimes, 0, "{etat:?}");
    // Le préparateur ne signe pas ; sans le droit de signer non plus.
    assert!(matches!(
        ent.cg_signer_etat_a(c.etab, c.sec, SEC, etat.id, t(9, 20))
            .await,
        Err(EntDbError::Forbidden)
    ));
    donner(
        &ent,
        c.etab,
        c.sec,
        &["tresorerie.gerer", "tresorerie.signer"],
    )
    .await;
    invalide(
        ent.cg_signer_etat_a(c.etab, c.sec, SEC, etat.id, t(9, 20))
            .await,
    );
    // La situation change entre la préparation et la signature : refus, il faut refaire l'état.
    let m5 = mouvement_du(&ent, &c, b.id, 80_00).await;
    ent.cg_defaire_rapprochement_a(
        c.etab,
        c.sec,
        SEC,
        m5.id,
        &MotifTresorerieBody {
            motif: "erreur de pointage".into(),
        },
        t(9, 20),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_signer_etat_a(c.etab, c.compta, COMPTA, etat.id, t(9, 20))
            .await,
    );
    en_conflit(
        ent.cg_defaire_rapprochement_a(
            c.etab,
            c.sec,
            SEC,
            m5.id,
            &MotifTresorerieBody {
                motif: "encore".into(),
            },
            t(9, 20),
        )
        .await,
    );
    ent.cg_rapprocher_a(
        c.etab,
        c.sec,
        SEC,
        m5.id,
        &RapprocherBody {
            ligne_ids: vec![ligne512(&e2)],
        },
        t(9, 20),
    )
    .await
    .unwrap();
    let etat = ent
        .cg_preparer_etat_a(c.etab, c.sec, SEC, b.id, &mois(2026, 10), t(9, 21))
        .await
        .unwrap();
    let signe = ent
        .cg_signer_etat_a(c.etab, c.compta, COMPTA, etat.id, t(9, 22))
        .await
        .unwrap();
    assert_eq!(
        (signe.etat.as_str(), signe.signe_par),
        ("signe", Some(c.compta))
    );
    en_conflit(
        ent.cg_signer_etat_a(c.etab, c.compta, COMPTA, etat.id, t(9, 22))
            .await,
    );
    en_conflit(
        ent.cg_preparer_etat_a(c.etab, c.sec, SEC, b.id, &mois(2026, 10), t(9, 22))
            .await,
    );
    // Pièce de clôture : un rapprochement du mois ne se défait plus ; la base refuse aussi toute altération.
    en_conflit(
        ent.cg_defaire_rapprochement_a(
            c.etab,
            c.sec,
            SEC,
            m120.id,
            &MotifTresorerieBody {
                motif: "trop tard".into(),
            },
            t(9, 23),
        )
        .await,
    );
    assert!(sql_echoue(
        &ent,
        &format!(
            "UPDATE ent_cg_etat_rapprochement SET ecart_inexplique_centimes = 5 WHERE id = '{}'",
            signe.id
        )
    )
    .await
    .contains("immuable"));
    assert!(sql_echoue(
        &ent,
        &format!(
            "DELETE FROM ent_cg_etat_rapprochement WHERE id = '{}'",
            signe.id
        )
    )
    .await
    .contains("immuable"));
    assert!(
        sql_echoue(&ent, "UPDATE ent_cg_releve SET nb_mouvements = 0")
            .await
            .contains("ajout seul")
    );
    assert!(sql_echoue(&ent, "DELETE FROM ent_cg_mouvement_bancaire")
        .await
        .contains("ajout seul"));
    assert!(
        sql_echoue(&ent, "DELETE FROM ent_cg_rapprochement_bancaire")
            .await
            .contains("ne se supprime pas")
    );
    assert!(sql_echoue(
        &ent,
        &format!(
            "UPDATE ent_cg_mouvement_bancaire SET etat = 'rapproche' WHERE id = '{}'",
            frais.id
        )
    )
    .await
    .contains("ne somment pas"));
    assert!(sql_echoue(
        &ent,
        &format!(
            "UPDATE ent_cg_compte_bancaire SET date_depart = '2026-09-01' WHERE id = '{}'",
            b.id
        )
    )
    .await
    .contains("figés"));
    // Liste des états, journal des gestes.
    assert_eq!(
        ent.cg_etats_a(c.etab, c.compta, COMPTA, b.id)
            .await
            .unwrap()
            .len(),
        1
    );
    let gestes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_geste WHERE action IN ('releve_importe', 'rapprochement_auto', 'rapprochement_manuel', 'rapprochement_defait', 'etat_rapprochement_signe', 'compte_bancaire_cree') AND etablissement_id = $1")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(gestes >= 9, "{gestes}");
    assert!(ent
        .cg_desactiver_compte_bancaire_a(c.etab, c.sec, SEC, b.id, t(9, 23))
        .await
        .is_ok());
    en_conflit(
        imp(csv
            .replace("120,50", "120,51")
            .replace("1216,50", "1216,51")
            .as_str())
        .await,
    );
}

/// Taux de rapprochement automatique sur un jeu fictif de 60 opérations aux montants distincts, dates identiques ou à un jour.
#[tokio::test]
async fn tresorerie_taux_de_rapprochement_automatique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["tresorerie.gerer"]).await;
    let b = banque(&ent, &c, 0).await;
    let mut csv = String::new();
    let mut somme = 0;
    for i in 0..60i64 {
        let montant = 1_000 + 137 * i;
        let jour = d(2026, 10, 1) + chrono::Duration::days(i % 28);
        let sens = if i % 3 == 0 { -1 } else { 1 };
        let piece = format!("PIECE{i:03}");
        let lignes = if sens == 1 {
            vec![lod("512000", montant, 0), lod("706100", 0, montant)]
        } else {
            vec![lod("606100", montant, 0), lod("512000", 0, montant)]
        };
        od_validee(&ent, &c, jour, &piece, lignes).await;
        // Quatre opérations sur cinq portent la référence ; le relevé est daté du même jour.
        let reference = if i % 5 == 4 { String::new() } else { piece };
        csv.push_str(&format!(
            "{jour};VIR {i};{};{reference}\n",
            (sens * montant) as f64 / 100.0
        ));
        somme += sens * montant;
    }
    let corps = ImporterReleveBody {
        format: "csv".into(),
        contenu: format!(
            "#solde_initial;0\n{csv}#solde_final;{}\n",
            somme as f64 / 100.0
        ),
    };
    let r = ent
        .cg_importer_releve_a(c.etab, c.sec, SEC, b.id, &corps, t(9, 16))
        .await
        .unwrap();
    assert_eq!(r.nb_nouveaux, 60);
    let auto = ent
        .cg_rapprocher_auto_a(c.etab, c.sec, SEC, b.id, t(9, 17))
        .await
        .unwrap();
    assert!(auto.taux_pour_cent >= 95, "{auto:?}");
}

/// Caisse : plafond, sorties bornées par le solde, annulation motivée, comptage vérifié par un tiers ; prévisionnel de trésorerie.
#[tokio::test]
async fn tresorerie_caisse_et_previsionnel() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["tresorerie.gerer"]).await;
    donner(&ent, c.etab, c.compta, &["tresorerie.signer"]).await;
    invalide(
        ent.cg_creer_caisse_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCaisseBody {
                libelle: "Caisse".into(),
                compte_numero: "512000".into(),
                plafond_centimes: 1,
            },
            t(9, 10),
        )
        .await,
    );
    invalide(
        ent.cg_creer_caisse_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCaisseBody {
                libelle: "Caisse".into(),
                compte_numero: "530000".into(),
                plafond_centimes: -1,
            },
            t(9, 10),
        )
        .await,
    );
    let k = ent
        .cg_creer_caisse_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCaisseBody {
                libelle: "Caisse de l'accueil".into(),
                compte_numero: "530000".into(),
                plafond_centimes: 100_000,
            },
            t(9, 10),
        )
        .await
        .unwrap();
    en_conflit(
        ent.cg_creer_caisse_a(
            c.etab,
            c.sec,
            SEC,
            &CreerCaisseBody {
                libelle: "Autre".into(),
                compte_numero: "530000".into(),
                plafond_centimes: 5,
            },
            t(9, 10),
        )
        .await,
    );
    let op = |sens: &str, m, j| OperationCaisseBody {
        date_operation: d(2026, 12, j),
        sens: sens.into(),
        montant_centimes: m,
        libelle: "Opération".into(),
        piece_ref: None,
    };
    en_conflit(
        ent.cg_operation_caisse_a(c.etab, c.sec, SEC, k.id, &op("sortie", 100, 8), t(9, 11))
            .await,
    );
    invalide(
        ent.cg_operation_caisse_a(c.etab, c.sec, SEC, k.id, &op("sortie", 0, 8), t(9, 11))
            .await,
    );
    invalide(
        ent.cg_operation_caisse_a(c.etab, c.sec, SEC, k.id, &op("autre", 100, 8), t(9, 11))
            .await,
    );
    invalide(
        ent.cg_operation_caisse_a(c.etab, c.sec, SEC, k.id, &op("entree", 100, 20), t(9, 11))
            .await,
    );
    let entree = ent
        .cg_operation_caisse_a(c.etab, c.sec, SEC, k.id, &op("entree", 50_000, 8), t(9, 11))
        .await
        .unwrap();
    ent.cg_operation_caisse_a(c.etab, c.sec, SEC, k.id, &op("sortie", 10_000, 9), t(9, 12))
        .await
        .unwrap();
    assert_eq!(
        ent.cg_caisses_a(c.etab, c.sec, SEC).await.unwrap()[0].solde_theorique_centimes,
        40_000
    );
    // Annuler l'entrée rendrait le solde négatif ; une sortie annulée rend l'argent.
    en_conflit(
        ent.cg_annuler_operation_caisse_a(
            c.etab,
            c.sec,
            SEC,
            entree.id,
            &MotifTresorerieBody {
                motif: "erreur".into(),
            },
            t(9, 13),
        )
        .await,
    );
    invalide(
        ent.cg_annuler_operation_caisse_a(
            c.etab,
            c.sec,
            SEC,
            entree.id,
            &MotifTresorerieBody { motif: " ".into() },
            t(9, 13),
        )
        .await,
    );
    // Comptage : l'écart exige un motif ; qui compte ne vérifie pas.
    let cpt = |m, motif: Option<&str>| ComptageCaisseBody {
        date_comptage: d(2026, 12, 9),
        solde_compte_centimes: m,
        motif_ecart: motif.map(str::to_string),
    };
    invalide(
        ent.cg_comptage_caisse_a(c.etab, c.sec, SEC, k.id, &cpt(39_000, None), t(9, 14))
            .await,
    );
    let ok = ent
        .cg_comptage_caisse_a(
            c.etab,
            c.sec,
            SEC,
            k.id,
            &cpt(39_000, Some("pièce de 10 € non retrouvée")),
            t(9, 14),
        )
        .await
        .unwrap();
    assert_eq!(
        (ok.solde_theorique_centimes, ok.ecart_centimes),
        (40_000, -1_000)
    );
    assert!(matches!(
        ent.cg_verifier_comptage_a(c.etab, c.sec, SEC, ok.id, t(9, 15))
            .await,
        Err(EntDbError::Forbidden)
    ));
    donner(
        &ent,
        c.etab,
        c.sec,
        &["tresorerie.gerer", "tresorerie.signer"],
    )
    .await;
    invalide(
        ent.cg_verifier_comptage_a(c.etab, c.sec, SEC, ok.id, t(9, 15))
            .await,
    );
    // Un second compte de la même personne ne vaut pas une autre personne.
    let (bis, _) = crate::tests_individu::compte(&ent, c.etab, COMPTA).await;
    donner(&ent, c.etab, bis, &["tresorerie.signer"]).await;
    let f_sec = crate::tests_individu::fiche_du_compte(&ent, c.etab, c.sec).await;
    let f_bis = crate::tests_individu::fiche_du_compte(&ent, c.etab, bis).await;
    let (relieur, _) = crate::tests_individu::compte(&ent, c.etab, SEC).await;
    ent.individu_relier_for_actor(c.etab, relieur, SEC, f_sec, f_bis, "doublon_agent", false)
        .await
        .unwrap();
    invalide(
        ent.cg_verifier_comptage_a(c.etab, bis, COMPTA, ok.id, t(9, 15))
            .await,
    );
    assert_eq!(
        ent.cg_verifier_comptage_a(c.etab, c.compta, COMPTA, ok.id, t(9, 15))
            .await
            .unwrap()
            .verifie_par,
        Some(c.compta)
    );
    en_conflit(
        ent.cg_verifier_comptage_a(c.etab, c.compta, COMPTA, ok.id, t(9, 15))
            .await,
    );
    assert_eq!(
        ent.cg_comptages_caisse_a(c.etab, c.sec, SEC, k.id)
            .await
            .unwrap()
            .len(),
        1
    );
    // Écart vérifié : une écriture équilibrée en brouillard, et le livre de caisse rejoint le compté.
    let solde = || async {
        ent.cg_caisses_a(c.etab, c.sec, SEC).await.unwrap()[0].solde_theorique_centimes
    };
    assert_eq!(solde().await, 39_000);
    let od: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT k.numero, l.debit_centimes, l.credit_centimes FROM ent_cg_ecriture_ligne l JOIN ent_cg_ecriture e ON e.id = l.ecriture_id \
           JOIN ent_cg_compte k ON k.id = l.compte_id WHERE e.etablissement_id = $1 AND e.piece_ref = 'ECART-CAISSE-20261209' \
            AND e.etat = 'brouillard' ORDER BY l.debit_centimes DESC",
    )
    .bind(c.etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(od.len(), 2);
    assert_eq!(
        (od[0].0.as_str(), od[0].1, od[1].2),
        ("658000", 1_000, 1_000)
    );
    assert!(od[1].0.starts_with("53"));
    let regul = ent
        .cg_operations_caisse_a(c.etab, c.sec, SEC, k.id)
        .await
        .unwrap()
        .into_iter()
        .find(|o| o.piece_ref.as_deref() == Some("ECART-CAISSE-20261209"))
        .unwrap();
    en_conflit(
        ent.cg_annuler_operation_caisse_a(
            c.etab,
            c.sec,
            SEC,
            regul.id,
            &MotifTresorerieBody {
                motif: "erreur".into(),
            },
            t(9, 15),
        )
        .await,
    );
    // Deux comptages du même écart : une fois le premier régularisé, le second ne le compte pas de nouveau.
    let premier = ent
        .cg_comptage_caisse_a(
            c.etab,
            c.sec,
            SEC,
            k.id,
            &cpt(38_500, Some("manque")),
            t(9, 15),
        )
        .await
        .unwrap();
    let second = ent
        .cg_comptage_caisse_a(
            c.etab,
            c.sec,
            SEC,
            k.id,
            &cpt(38_500, Some("manque")),
            t(9, 15),
        )
        .await
        .unwrap();
    ent.cg_verifier_comptage_a(c.etab, c.compta, COMPTA, second.id, t(9, 16))
        .await
        .unwrap();
    en_conflit(
        ent.cg_verifier_comptage_a(c.etab, c.compta, COMPTA, premier.id, t(9, 17))
            .await,
    );
    assert_eq!(solde().await, 38_500);
    // Excédent : comptage vérifié = écriture au crédit de 758000 et entrée de régularisation.
    let exces = ent
        .cg_comptage_caisse_a(
            c.etab,
            c.sec,
            SEC,
            k.id,
            &cpt(39_000, Some("excédent : pièces retrouvées")),
            t(9, 16),
        )
        .await
        .unwrap();
    assert_eq!(exces.ecart_centimes, 500);
    ent.cg_verifier_comptage_a(c.etab, c.compta, COMPTA, exces.id, t(9, 16))
        .await
        .unwrap();
    assert_eq!(solde().await, 39_000);
    let plus: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT k.numero, l.debit_centimes, l.credit_centimes FROM ent_cg_ecriture_ligne l JOIN ent_cg_ecriture e ON e.id = l.ecriture_id \
           JOIN ent_cg_compte k ON k.id = l.compte_id WHERE e.etablissement_id = $1 AND e.libelle LIKE 'Écart de caisse en plus%' \
            AND e.etat = 'brouillard' ORDER BY l.credit_centimes DESC",
    )
    .bind(c.etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(plus.len(), 2);
    assert_eq!(
        (plus[0].0.as_str(), plus[0].2, plus[1].1),
        ("758000", 500, 500)
    );
    assert!(plus[1].0.starts_with("53"));
    // Clôture : jamais avec de l'argent en caisse.
    en_conflit(
        ent.cg_cloturer_caisse_a(c.etab, c.sec, SEC, k.id, t(9, 17))
            .await,
    );
    // Au-dessus du plafond : signalé.
    ent.cg_operation_caisse_a(c.etab, c.sec, SEC, k.id, &op("entree", 70_000, 9), t(9, 16))
        .await
        .unwrap();
    assert!(ent.cg_caisses_a(c.etab, c.sec, SEC).await.unwrap()[0].au_dessus_du_plafond);
    // Vidée puis comptée par l'un et vérifiée par l'autre : elle se clôture, et ne reçoit plus rien.
    ent.cg_operation_caisse_a(
        c.etab,
        c.sec,
        SEC,
        k.id,
        &op("sortie", 109_000, 9),
        t(9, 18),
    )
    .await
    .unwrap();
    let vide = ent
        .cg_comptage_caisse_a(c.etab, c.sec, SEC, k.id, &cpt(0, None), t(9, 19))
        .await
        .unwrap();
    en_conflit(
        ent.cg_cloturer_caisse_a(c.etab, c.sec, SEC, k.id, t(9, 19))
            .await,
    );
    ent.cg_verifier_comptage_a(c.etab, c.compta, COMPTA, vide.id, t(9, 20))
        .await
        .unwrap();
    ent.cg_cloturer_caisse_a(c.etab, c.sec, SEC, k.id, t(9, 21))
        .await
        .unwrap();
    en_conflit(
        ent.cg_operation_caisse_a(c.etab, c.sec, SEC, k.id, &op("entree", 100, 9), t(9, 22))
            .await,
    );
    assert!(sql_echoue(
        &ent,
        &format!(
            "UPDATE ent_cg_caisse_operation SET montant_centimes = 1 WHERE id = '{}'",
            entree.id
        )
    )
    .await
    .contains("annulation"));
    assert!(sql_echoue(&ent, "DELETE FROM ent_cg_caisse_comptage")
        .await
        .contains("ajout seul"));

    // Prévisionnel (le 9 décembre 2026, mercredi) : banque 1 000 € ; fournisseur à payer le 18 ; paie et subvention saisies.
    let b = banque(&ent, &c, 100_000).await;
    let fou = tiers(&ent, &c, "fournisseur", None).await;
    let mut ligne_fou = lod("401000", 0, 20_000);
    ligne_fou.tiers_id = Some(fou.id);
    ligne_fou.echeance = Some(d(2026, 12, 18));
    od_validee(
        &ent,
        &c,
        d(2026, 12, 2),
        "FAC-FOU",
        vec![lod("606100", 20_000, 0), ligne_fou],
    )
    .await;
    let prev = |j: NaiveDate, m, nature: &str| PrevisionBody {
        date_prevue: j,
        montant_centimes: m,
        nature: nature.into(),
        libelle: "Prévision".into(),
    };
    invalide(
        ent.cg_saisir_prevision_a(
            c.etab,
            c.sec,
            SEC,
            &prev(d(2026, 12, 15), 0, "paie"),
            t(9, 17),
        )
        .await,
    );
    invalide(
        ent.cg_saisir_prevision_a(
            c.etab,
            c.sec,
            SEC,
            &prev(d(2026, 12, 15), 5, "cadeau"),
            t(9, 17),
        )
        .await,
    );
    let paie = ent
        .cg_saisir_prevision_a(
            c.etab,
            c.sec,
            SEC,
            &prev(d(2026, 12, 15), -30_000, "paie"),
            t(9, 17),
        )
        .await
        .unwrap();
    ent.cg_saisir_prevision_a(
        c.etab,
        c.sec,
        SEC,
        &prev(d(2026, 12, 20), 10_000, "subvention"),
        t(9, 17),
    )
    .await
    .unwrap();
    let p = ent
        .cg_previsionnel_a(c.etab, c.sec, SEC, 13, t(9, 18))
        .await
        .unwrap();
    assert_eq!(
        (
            p.solde_depart_centimes,
            p.semaines.len(),
            p.semaines[0].debut
        ),
        (100_000, 13, d(2026, 12, 7))
    );
    assert_eq!(p.semaines[1].debut, d(2026, 12, 14));
    assert_eq!(
        (
            p.semaines[1].decaissements_fournisseurs_centimes,
            p.semaines[1].manuel_centimes,
            p.semaines[1].solde_fin_centimes
        ),
        (-20_000, -20_000, 60_000)
    );
    assert_eq!(p.premiere_semaine_negative, None);
    // Prévision retirée : sort du calcul ; une grosse sortie fait apparaître la première semaine négative.
    ent.cg_retirer_prevision_a(c.etab, c.sec, SEC, paie.id, t(9, 19))
        .await
        .unwrap();
    invalide(
        ent.cg_retirer_prevision_a(c.etab, c.sec, SEC, paie.id, t(9, 19))
            .await,
    );
    assert_eq!(
        ent.cg_previsions_a(c.etab, c.sec, SEC).await.unwrap().len(),
        1
    );
    ent.cg_saisir_prevision_a(
        c.etab,
        c.sec,
        SEC,
        &prev(d(2027, 1, 4), -200_000, "emprunt"),
        t(9, 19),
    )
    .await
    .unwrap();
    let p = ent
        .cg_previsionnel_a(c.etab, c.sec, SEC, 13, t(9, 20))
        .await
        .unwrap();
    assert_eq!(p.premiere_semaine_negative, Some(d(2027, 1, 4)));
    invalide(ent.cg_previsionnel_a(c.etab, c.sec, SEC, 0, t(9, 20)).await);
    invalide(
        ent.cg_previsionnel_a(c.etab, c.sec, SEC, 53, t(9, 20))
            .await,
    );
    // Créances des familles : un règlement non lettré, sans échéance, s'impute sur l'échéance la plus ancienne de la famille.
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let mut ids = Vec::new();
    for (jour, montant, ech) in [
        (d(2026, 12, 3), 10_000, d(2026, 12, 21)),
        (d(2026, 12, 3), 5_000, d(2027, 1, 12)),
    ] {
        let e = ent
            .cg_comptabiliser(
                c.etab,
                c.sec,
                &facture(Uuid::new_v4(), jour, fam.id, montant, 0),
                false,
                t(9, 19),
            )
            .await
            .unwrap();
        sqlx::query("UPDATE ent_cg_ecriture_ligne l SET echeance = $2 FROM ent_cg_compte k WHERE l.ecriture_id = $1 AND k.id = l.compte_id AND k.numero LIKE '411%'")
            .bind(e.id)
            .bind(ech)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        ids.push(e.id);
    }
    let r = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &encaissement(Uuid::new_v4(), d(2026, 12, 4), fam.id, 12_000, "REG-FAM"),
            false,
            t(9, 19),
        )
        .await
        .unwrap();
    ids.push(r.id);
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody { ecriture_ids: ids },
        t(9, 19),
    )
    .await
    .unwrap();
    let p = ent
        .cg_previsionnel_a(c.etab, c.sec, SEC, 13, t(9, 20))
        .await
        .unwrap();
    let du: Vec<(NaiveDate, i64)> = p
        .semaines
        .iter()
        .filter(|x| x.encaissements_clients_centimes != 0)
        .map(|x| (x.debut, x.encaissements_clients_centimes))
        .collect();
    assert_eq!(du, vec![(d(2027, 1, 11), 3_000)], "{p:?}");
    let _ = b;
}

// ───────────────────────── Lot CG9b : lettrage, balance du cabinet, dossier de révision (migration 2990) ─────────────────────────
//
// | Règle | Test |
// |---|---|
// | lettrage manuel équilibré, ligne unique, délettrage motivé sans toucher l'écriture, code jamais réutilisé, droits | `lettrage_manuel_et_delettrage` |
// | lettrage automatique : proposition sans effet, application | `lettrage_automatique` |
// | balance du cabinet : équilibre, doublon, écarts, justification, annulation, immuabilité | `balance_du_cabinet_et_ecarts` |
// | révision : préparé ≠ revu (R-CG23), compte inchangé, visa immuable | `dossier_de_revision` |

fn encaissement(
    fait: Uuid,
    jour: NaiveDate,
    tiers_id: Uuid,
    montant: i64,
    piece: &str,
) -> FaitComptable {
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
        imputations: vec![ImputationFait {
            role: "montant".into(),
            montant_centimes: montant,
            compte_numero: None,
            tiers_id: Some(tiers_id),
        }],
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
        ids.push(
            ent.cg_comptabiliser(c.etab, c.sec, &e, false, t(9, 13))
                .await
                .unwrap()
                .id,
        );
    }
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: ids.clone(),
        },
        t(9, 16),
    )
    .await
    .unwrap();
    ids
}

async fn lignes_411(ent: &PgEnt, c: &Cg, fam: &TiersDto, etat: &str) -> Vec<LigneLettrableDto> {
    ent.cg_lignes_lettrables_a(
        c.etab,
        c.sec,
        SEC,
        "411000",
        Some(fam.numero.as_str()),
        etat,
    )
    .await
    .unwrap()
}

fn ligne_de(l: &[LigneLettrableDto], debit: i64, credit: i64) -> &LigneLettrableDto {
    l.iter()
        .find(|x| x.debit_centimes == debit && x.credit_centimes == credit)
        .expect("ligne")
}

#[tokio::test]
async fn lettrage_manuel_et_delettrage() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let ecritures = jeu_lettrage(&ent, &c, &fam).await;
    let l = lignes_411(&ent, &c, &fam, "non_lettrees").await;
    assert_eq!(l.len(), 4);
    assert!(
        l.iter().all(|x| x.tiers_nom.is_none()),
        "aucun nom sans facturation.lire"
    );
    let (f1, f2, e1, e2) = (
        ligne_de(&l, 10_000, 0).ligne_id,
        ligne_de(&l, 50_00, 0).ligne_id,
        ligne_de(&l, 0, 10_000).ligne_id,
        ligne_de(&l, 0, 30_00).ligne_id,
    );
    let empreinte_avant: Option<String> =
        sqlx::query_scalar("SELECT empreinte FROM ent_cg_ecriture WHERE id = $1")
            .bind(ecritures[0])
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    // Droits : lire pour consulter, saisir pour lettrer.
    assert!(matches!(
        ent.cg_lettrer_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            &LettrerBody {
                ligne_ids: vec![f1, e1]
            },
            t(9, 17)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.cg_lignes_lettrables_a(c.etab, cast.prof.user_id, "prof", "411000", None, "toutes")
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Refus : déséquilibré, une seule ligne, doublon dans la demande, ligne inconnue.
    invalide(
        ent.cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &LettrerBody {
                ligne_ids: vec![f1, e2],
            },
            t(9, 17),
        )
        .await,
    );
    invalide(
        ent.cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &LettrerBody {
                ligne_ids: vec![f1],
            },
            t(9, 17),
        )
        .await,
    );
    invalide(
        ent.cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &LettrerBody {
                ligne_ids: vec![f1, f1, e1],
            },
            t(9, 17),
        )
        .await,
    );
    invalide(
        ent.cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &LettrerBody {
                ligne_ids: vec![f1, Uuid::new_v4()],
            },
            t(9, 17),
        )
        .await,
    );
    // Une ligne de produit (706100) ne se lettre pas.
    let produit: Vec<Uuid> = sqlx::query_scalar("SELECT l.id FROM ent_cg_ecriture_ligne l JOIN ent_cg_compte c ON c.id = l.compte_id WHERE l.ecriture_id = $1 AND c.numero = '706100'")
        .bind(ecritures[0]).fetch_all(ent.pool_verif()).await.unwrap();
    invalide(
        ent.cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &LettrerBody {
                ligne_ids: vec![produit[0], f1],
            },
            t(9, 17),
        )
        .await,
    );
    // Lettrage équilibré F1 ↔ E1 ; F2 + E2 (50 ≠ 30) reste ouvert.
    let lot = ent
        .cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &LettrerBody {
                ligne_ids: vec![f1, e1],
            },
            t(9, 17),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            lot.code.as_str(),
            lot.mode.as_str(),
            lot.nb_lignes,
            lot.montant_centimes
        ),
        ("A", "manuel", 2, 10_000)
    );
    en_conflit(
        ent.cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &LettrerBody {
                ligne_ids: vec![f1, e1],
            },
            t(9, 18),
        )
        .await,
    );
    assert_eq!(lignes_411(&ent, &c, &fam, "non_lettrees").await.len(), 2);
    let lettrees = lignes_411(&ent, &c, &fam, "lettrees").await;
    assert!(lettrees
        .iter()
        .all(|x| x.lettrage_code.as_deref() == Some("A")));
    // Le lettrage ne touche pas l'écriture : empreinte et montants inchangés.
    let empreinte_apres: Option<String> =
        sqlx::query_scalar("SELECT empreinte FROM ent_cg_ecriture WHERE id = $1")
            .bind(ecritures[0])
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(empreinte_avant, empreinte_apres);
    assert!(ent
        .cg_verifier_integrite_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 19))
        .await
        .unwrap()
        .anomalies
        .is_empty());
    // Délettrage : droit `valider`, motif obligatoire, une seule fois.
    let motif = DelettrerBody {
        motif: "Erreur de rapprochement".into(),
    };
    assert!(matches!(
        ent.cg_delettrer_a(c.etab, cast.prof.user_id, "prof", lot.id, &motif, t(9, 20))
            .await,
        Err(EntDbError::Forbidden)
    ));
    invalide(
        ent.cg_delettrer_a(
            c.etab,
            c.compta,
            COMPTA,
            lot.id,
            &DelettrerBody { motif: " ".into() },
            t(9, 20),
        )
        .await,
    );
    invalide(
        ent.cg_delettrer_a(c.etab, c.compta, COMPTA, Uuid::new_v4(), &motif, t(9, 20))
            .await,
    );
    let dl = ent
        .cg_delettrer_a(c.etab, c.compta, COMPTA, lot.id, &motif, t(9, 20))
        .await
        .unwrap();
    assert!(
        dl.delettre_le.is_some() && dl.delettre_motif.as_deref() == Some("Erreur de rapprochement")
    );
    en_conflit(
        ent.cg_delettrer_a(c.etab, c.compta, COMPTA, lot.id, &motif, t(9, 21))
            .await,
    );
    assert_eq!(lignes_411(&ent, &c, &fam, "non_lettrees").await.len(), 4);
    assert!(ent
        .cg_lettrages_a(c.etab, c.sec, SEC, Some("411000"), false)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.cg_lettrages_a(c.etab, c.sec, SEC, None, true)
            .await
            .unwrap()
            .len(),
        1
    );
    // Le code A n'est jamais réutilisé.
    let lot2 = ent
        .cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &LettrerBody {
                ligne_ids: vec![f1, e1],
            },
            t(9, 22),
        )
        .await
        .unwrap();
    assert_eq!(lot2.code, "B");
    // Plusieurs lignes : F2 50 = E2 30 + 20 manquants → refusé ; F1 + F2 vs E1 + E2 : 150 ≠ 130.
    invalide(
        ent.cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &LettrerBody {
                ligne_ids: vec![f2, e2],
            },
            t(9, 22),
        )
        .await,
    );
    // En base : le lot est immuable, jamais supprimé ; les lignes de lot en ajout seul.
    for sql in [
        format!("DELETE FROM ent_cg_lettrage WHERE id = '{}'", lot.id),
        format!(
            "UPDATE ent_cg_lettrage SET delettre_motif = 'autre motif' WHERE id = '{}'",
            lot.id
        ),
        format!(
            "UPDATE ent_cg_lettrage SET nb_lignes = 9 WHERE id = '{}'",
            lot2.id
        ),
        format!(
            "DELETE FROM ent_cg_lettrage_ligne WHERE lettrage_id = '{}'",
            lot.id
        ),
    ] {
        let m = sql_echoue(&ent, &sql).await;
        assert!(m.contains("lettrage"), "{sql} : {m}");
    }
    // Le montant d'une ligne validée reste intouchable.
    let m = sql_echoue(
        &ent,
        &format!("UPDATE ent_cg_ecriture_ligne SET debit_centimes = 1 WHERE id = '{f1}'"),
    )
    .await;
    assert!(m.contains("immuable"), "{m}");
}

#[tokio::test]
async fn lettrage_automatique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    jeu_lettrage(&ent, &c, &fam).await;
    let b = |appliquer| LettrageAutoBody {
        compte_numero: Some("411000".into()),
        appliquer,
    };
    assert!(matches!(
        ent.cg_lettrage_auto_a(c.etab, cast.prof.user_id, "prof", &b(false), t(9, 17))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Proposition seule : rien n'est lettré.
    let r = ent
        .cg_lettrage_auto_a(c.etab, c.sec, SEC, &b(false), t(9, 17))
        .await
        .unwrap();
    assert!(!r.appliquee && r.lettrages.is_empty());
    assert_eq!(
        r.propositions.len(),
        1,
        "seul F1 100,00 ↔ E1 100,00 s'équilibre : {:?}",
        r.propositions
    );
    assert_eq!(
        (
            r.propositions[0].regle.as_str(),
            r.propositions[0].montant_centimes
        ),
        ("montant", 10_000)
    );
    assert_eq!(lignes_411(&ent, &c, &fam, "non_lettrees").await.len(), 4);
    // Application : un lot automatique, F2 et E2 restent ouverts ; le second passage ne propose plus rien.
    let r = ent
        .cg_lettrage_auto_a(c.etab, c.sec, SEC, &b(true), t(9, 18))
        .await
        .unwrap();
    assert!(r.appliquee && r.lettrages.len() == 1);
    assert_eq!(
        (
            r.lettrages[0].mode.as_str(),
            r.lettrages[0].regle.as_deref(),
            r.lettrages[0].code.as_str()
        ),
        ("automatique", Some("montant"), "A")
    );
    assert_eq!(lignes_411(&ent, &c, &fam, "non_lettrees").await.len(), 2);
    assert!(ent
        .cg_lettrage_auto_a(c.etab, c.sec, SEC, &b(true), t(9, 19))
        .await
        .unwrap()
        .propositions
        .is_empty());
}

fn csv_balance(ligne_411: &str, produit: &str) -> String {
    format!("Compte;Libellé;Débit;Crédit\n411000;Clients;{ligne_411};\n512000;Banque;130,00;\n706100;Scolarité;;{produit}\n")
}

#[tokio::test]
async fn balance_du_cabinet_et_ecarts() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    jeu_lettrage(&ent, &c, &fam).await;
    let imp = |csv: String, source: &str| ImporterBalanceCabinetBody {
        exercice_id: c.exercice,
        date_balance: d(2026, 10, 31),
        source: source.into(),
        csv: Some(csv),
        lignes: vec![],
    };
    // Droit `valider` ; déséquilibre, doublon de compte, fichier illisible, exercice inconnu refusés.
    assert!(matches!(
        ent.cg_importer_balance_cabinet_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            &imp(csv_balance("20,00", "150,00"), "Cabinet"),
            t(9, 20)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    invalide(
        ent.cg_importer_balance_cabinet_a(
            c.etab,
            c.compta,
            COMPTA,
            &imp(csv_balance("21,00", "150,00"), "Cabinet"),
            t(9, 20),
        )
        .await,
    );
    invalide(
        ent.cg_importer_balance_cabinet_a(
            c.etab,
            c.compta,
            COMPTA,
            &imp("411000;Clients;abc;".into(), "Cabinet"),
            t(9, 20),
        )
        .await,
    );
    invalide(
        ent.cg_importer_balance_cabinet_a(
            c.etab,
            c.compta,
            COMPTA,
            &imp("411000;A;1,00;\n411000;B;;1,00".into(), "Cabinet"),
            t(9, 20),
        )
        .await,
    );
    invalide(
        ent.cg_importer_balance_cabinet_a(
            c.etab,
            c.compta,
            COMPTA,
            &ImporterBalanceCabinetBody {
                exercice_id: Uuid::new_v4(),
                ..imp(csv_balance("20,00", "150,00"), "Cabinet")
            },
            t(9, 20),
        )
        .await,
    );
    // Import concordant.
    let b1 = ent
        .cg_importer_balance_cabinet_a(
            c.etab,
            c.compta,
            COMPTA,
            &imp(csv_balance("20,00", "150,00"), "Cabinet, octobre"),
            t(9, 20),
        )
        .await
        .unwrap();
    assert_eq!(b1.nb_comptes, 3);
    en_conflit(
        ent.cg_importer_balance_cabinet_a(
            c.etab,
            c.compta,
            COMPTA,
            &imp(csv_balance("20,00", "150,00"), "Cabinet, octobre (bis)"),
            t(9, 21),
        )
        .await,
    );
    let r = ent
        .cg_rapprochement_cabinet_a(c.etab, c.sec, SEC, b1.id)
        .await
        .unwrap();
    assert_eq!(
        (r.nb_ecarts, r.nb_ecarts_non_justifies),
        (0, 0),
        "{:?}",
        r.comptes
    );
    // Écarts : 411000 à 25,00 et 706100 à 155,00 côté cabinet.
    let b2 = ent
        .cg_importer_balance_cabinet_a(
            c.etab,
            c.compta,
            COMPTA,
            &imp(csv_balance("25,00", "155,00"), "Cabinet, octobre corrigé"),
            t(9, 22),
        )
        .await
        .unwrap();
    let r = ent
        .cg_rapprochement_cabinet_a(c.etab, c.sec, SEC, b2.id)
        .await
        .unwrap();
    assert_eq!((r.nb_ecarts, r.nb_ecarts_non_justifies), (2, 2));
    let e411 = r
        .comptes
        .iter()
        .find(|x| x.compte_numero == "411000")
        .unwrap();
    assert_eq!(
        (
            e411.statut.as_str(),
            e411.ecart_centimes,
            e411.scolia_solde_centimes,
            e411.cabinet_solde_centimes
        ),
        ("ecart", -5_00, 20_00, 25_00)
    );
    // Justification : droit `saisir`, texte obligatoire, pas sur un compte concordant ; elle se remplace.
    let j = |n: &str, t_: &str| JustifierEcartBody {
        compte_numero: n.into(),
        justification: t_.into(),
    };
    assert!(matches!(
        ent.cg_justifier_ecart_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            b2.id,
            &j("411000", "règlement en transit"),
            t(9, 23)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    invalide(
        ent.cg_justifier_ecart_a(c.etab, c.sec, SEC, b2.id, &j("411000", " "), t(9, 23))
            .await,
    );
    invalide(
        ent.cg_justifier_ecart_a(
            c.etab,
            c.sec,
            SEC,
            b2.id,
            &j("512000", "sans objet"),
            t(9, 23),
        )
        .await,
    );
    ent.cg_justifier_ecart_a(
        c.etab,
        c.sec,
        SEC,
        b2.id,
        &j("411000", "règlement en transit"),
        t(9, 23),
    )
    .await
    .unwrap();
    let r = ent
        .cg_justifier_ecart_a(
            c.etab,
            c.sec,
            SEC,
            b2.id,
            &j("411000", "règlement en transit, reçu le 2"),
            t(10, 0),
        )
        .await
        .unwrap();
    assert_eq!((r.nb_ecarts, r.nb_ecarts_non_justifies), (2, 1));
    assert_eq!(
        r.comptes
            .iter()
            .find(|x| x.compte_numero == "411000")
            .unwrap()
            .justification
            .as_deref(),
        Some("règlement en transit, reçu le 2")
    );
    // Annulation motivée : l'import reste tracé, il ne se justifie plus ; le même fichier peut être réimporté.
    invalide(
        ent.cg_annuler_balance_cabinet_a(
            c.etab,
            c.compta,
            COMPTA,
            b2.id,
            &AnnulerBalanceCabinetBody { motif: "".into() },
            t(10, 1),
        )
        .await,
    );
    ent.cg_annuler_balance_cabinet_a(
        c.etab,
        c.compta,
        COMPTA,
        b2.id,
        &AnnulerBalanceCabinetBody {
            motif: "Mauvais fichier".into(),
        },
        t(10, 1),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_annuler_balance_cabinet_a(
            c.etab,
            c.compta,
            COMPTA,
            b2.id,
            &AnnulerBalanceCabinetBody {
                motif: "Mauvais fichier".into(),
            },
            t(10, 2),
        )
        .await,
    );
    en_conflit(
        ent.cg_justifier_ecart_a(c.etab, c.sec, SEC, b2.id, &j("706100", "autre"), t(10, 2))
            .await,
    );
    assert_eq!(
        ent.cg_balances_cabinet_a(c.etab, c.sec, SEC, c.exercice)
            .await
            .unwrap()
            .len(),
        2
    );
    ent.cg_importer_balance_cabinet_a(
        c.etab,
        c.compta,
        COMPTA,
        &imp(csv_balance("25,00", "155,00"), "Cabinet, octobre corrigé"),
        t(10, 3),
    )
    .await
    .unwrap();
    // Immuabilité en base.
    for sql in [
        format!(
            "UPDATE ent_cg_balance_cabinet_ligne SET debit_centimes = 1 WHERE balance_id = '{}'",
            b1.id
        ),
        format!(
            "DELETE FROM ent_cg_balance_cabinet_ligne WHERE balance_id = '{}'",
            b1.id
        ),
        format!("DELETE FROM ent_cg_balance_cabinet WHERE id = '{}'", b1.id),
        format!(
            "UPDATE ent_cg_balance_cabinet SET source = 'autre' WHERE id = '{}'",
            b1.id
        ),
    ] {
        let m = sql_echoue(&ent, &sql).await;
        assert!(m.contains("balance du cabinet"), "{sql} : {m}");
    }
}

#[tokio::test]
async fn dossier_de_revision() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    jeu_lettrage(&ent, &c, &fam).await;
    let dossier = ent
        .cg_dossier_revision_a(c.etab, c.sec, SEC, c.exercice)
        .await
        .unwrap();
    assert_eq!(dossier.nb_revus, 0);
    let l411 = dossier
        .comptes
        .iter()
        .find(|x| x.compte_numero == "411000")
        .unwrap();
    assert_eq!(
        (
            l411.nb_lignes,
            l411.solde_centimes,
            l411.nb_lignes_non_lettrees,
            l411.statut.as_str()
        ),
        (4, 20_00, 4, "a_revoir")
    );
    assert_eq!(l411.nb_lignes_sans_piece, 0);
    assert!(l411.ecart_cabinet_centimes.is_none());
    let prep = |n: &str| PreparerRevisionBody {
        exercice_id: c.exercice,
        compte_numero: n.into(),
        commentaire: Some("Soldes vérifiés".into()),
    };
    let visa = |n: &str| VisaRevisionBody {
        exercice_id: c.exercice,
        compte_numero: n.into(),
    };
    assert!(matches!(
        ent.cg_preparer_revision_a(c.etab, cast.prof.user_id, "prof", &prep("411000"), t(9, 20))
            .await,
        Err(EntDbError::Forbidden)
    ));
    invalide(
        ent.cg_preparer_revision_a(c.etab, c.sec, SEC, &prep("999999"), t(9, 20))
            .await,
    );
    // Viser un compte non préparé : refusé.
    en_conflit(
        ent.cg_viser_revision_a(c.etab, c.compta, COMPTA, &visa("411000"), t(9, 20))
            .await,
    );
    ent.cg_preparer_revision_a(c.etab, c.sec, SEC, &prep("411000"), t(9, 21))
        .await
        .unwrap();
    // Qui prépare ne revoit pas (R-CG23).
    en_conflit(
        ent.cg_viser_revision_a(c.etab, c.sec, SEC, &visa("411000"), t(9, 22))
            .await,
    );
    let d1 = ent
        .cg_viser_revision_a(c.etab, c.compta, COMPTA, &visa("411000"), t(9, 22))
        .await
        .unwrap();
    assert_eq!(d1.nb_revus, 1);
    assert_eq!(
        d1.comptes
            .iter()
            .find(|x| x.compte_numero == "411000")
            .unwrap()
            .statut,
        "revu"
    );
    en_conflit(
        ent.cg_viser_revision_a(c.etab, c.compta, COMPTA, &visa("411000"), t(9, 23))
            .await,
    );
    // Un compte revu ne se reprépare pas (visa immuable).
    assert!(ent
        .cg_preparer_revision_a(c.etab, c.sec, SEC, &prep("411000"), t(9, 23))
        .await
        .is_err());
    // Le compte bouge entre la préparation et le visa : refusé.
    ent.cg_preparer_revision_a(c.etab, c.sec, SEC, &prep("706100"), t(10, 0))
        .await
        .unwrap();
    let nv = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 20), fam.id, 10_00, 0),
            false,
            t(10, 0),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![nv.id],
        },
        t(10, 1),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_viser_revision_a(c.etab, c.compta, COMPTA, &visa("706100"), t(10, 2))
            .await,
    );
    // Le solde d'un compte revu a changé : il repasse « à revoir », se prépare et se vise de nouveau, l'ancien visa reste en trace.
    let d2 = ent
        .cg_dossier_revision_a(c.etab, c.sec, SEC, c.exercice)
        .await
        .unwrap();
    assert_eq!(d2.nb_revus, 0);
    assert_eq!(
        d2.comptes
            .iter()
            .find(|x| x.compte_numero == "411000")
            .unwrap()
            .statut,
        "a_revoir"
    );
    ent.cg_preparer_revision_a(c.etab, c.sec, SEC, &prep("411000"), t(10, 2))
        .await
        .unwrap();
    let d3 = ent
        .cg_viser_revision_a(c.etab, c.compta, COMPTA, &visa("411000"), t(10, 2))
        .await
        .unwrap();
    assert_eq!(d3.nb_revus, 1);
    let anciens: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_cg_revision_visa WHERE etablissement_id = $1")
            .bind(c.etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(anciens, 1);
    assert!(sql_echoue(&ent, "DELETE FROM ent_cg_revision_visa")
        .await
        .contains("ajout seul"));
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
                LigneBalanceCabinetBody {
                    compte_numero: "411000".into(),
                    libelle: None,
                    debit_centimes: 30_00,
                    credit_centimes: 0,
                },
                LigneBalanceCabinetBody {
                    compte_numero: "706100".into(),
                    libelle: None,
                    debit_centimes: 0,
                    credit_centimes: 30_00,
                },
            ],
        },
        t(10, 3),
    )
    .await
    .unwrap();
    let dossier = ent
        .cg_dossier_revision_a(c.etab, c.sec, SEC, c.exercice)
        .await
        .unwrap();
    assert!(dossier
        .comptes
        .iter()
        .all(|x| x.ecart_cabinet_centimes.is_some()));
}

/// États de contrôle (§21.7, migration inchangée) : grand livre, récapitulatif des journaux, balance à une date, balance âgée ; tout se
/// lit sur les écritures validées, les tiers sortent par leur numéro, le droit de lecture est exigé.
#[tokio::test]
async fn etats_de_controle_sur_ecritures_validees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    let a = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 5), fam.id, 90_00, 10_00),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    let b = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &facture(Uuid::new_v4(), d(2026, 10, 6), fam.id, 45_50, 0),
            false,
            t(9, 13),
        )
        .await
        .unwrap();
    // Un brouillard n'apparaît dans aucun état.
    ent.cg_comptabiliser(
        c.etab,
        c.sec,
        &facture(Uuid::new_v4(), d(2026, 10, 7), fam.id, 1_00, 0),
        false,
        t(9, 13),
    )
    .await
    .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![a.id, b.id],
        },
        t(9, 14),
    )
    .await
    .unwrap();

    assert!(matches!(
        ent.cg_balance_detaillee_a(c.etab, cast.prof.user_id, "prof", c.exercice, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let tout = (None, None);
    invalide(
        ent.cg_grand_livre_a(c.etab, c.sec, SEC, c.exercice, "999999", tout)
            .await,
    );
    invalide(
        ent.cg_grand_livre_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            "411000",
            (Some(d(2026, 11, 1)), Some(d(2026, 10, 1))),
        )
        .await,
    );
    invalide(
        ent.cg_grand_livre_a(c.etab, c.sec, SEC, Uuid::new_v4(), "411000", tout)
            .await,
    );

    // Grand livre du compte client : deux lignes validées, tiers par numéro, solde progressif.
    let gl = ent
        .cg_grand_livre_a(c.etab, c.sec, SEC, c.exercice, "411000", tout)
        .await
        .unwrap();
    assert_eq!(gl.lignes.len(), 2);
    assert!(gl
        .lignes
        .iter()
        .all(|l| l.tiers_numero.as_deref() == Some(fam.numero.as_str()) && l.journal_code == "VT"));
    assert_eq!(
        (
            gl.lignes[0].solde_centimes,
            gl.lignes[1].solde_centimes,
            gl.solde_centimes
        ),
        (9_000, 13_550, 13_550)
    );
    assert_eq!(
        (
            gl.total_debit_centimes,
            gl.total_credit_centimes,
            gl.report_centimes
        ),
        (13_550, 0, 0)
    );
    // Période : le report reprend ce qui précède.
    let gl = ent
        .cg_grand_livre_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            "411000",
            (Some(d(2026, 10, 6)), None),
        )
        .await
        .unwrap();
    assert_eq!(
        (gl.report_centimes, gl.lignes.len(), gl.solde_centimes),
        (9_000, 1, 13_550)
    );

    // Journaux : numérotation continue, totaux équilibrés.
    let jr = ent
        .cg_journaux_recap_a(c.etab, c.sec, SEC, c.exercice, None, None)
        .await
        .unwrap();
    let vt = jr.iter().find(|j| j.journal_code == "VT").unwrap();
    assert_eq!(
        (vt.nb_ecritures, vt.premier_numero, vt.dernier_numero),
        (2, Some(1), Some(2))
    );
    assert_eq!(vt.debit_centimes, vt.credit_centimes);

    // Balance à une date : au 5 octobre, seule la première facture ; équilibrée.
    let bal = ent
        .cg_balance_detaillee_a(c.etab, c.sec, SEC, c.exercice, Some(d(2026, 10, 5)))
        .await
        .unwrap();
    assert_eq!(bal.total_debit_centimes, bal.total_credit_centimes);
    let l = bal
        .lignes
        .iter()
        .find(|l| l.compte_numero == "411000")
        .unwrap();
    assert_eq!(
        (
            l.debit_centimes,
            l.solde_debiteur_centimes,
            l.solde_crediteur_centimes
        ),
        (9_000, 9_000, 0)
    );
    let tout_ = ent
        .cg_balance_detaillee_a(c.etab, c.sec, SEC, c.exercice, None)
        .await
        .unwrap();
    assert_eq!(
        tout_
            .lignes
            .iter()
            .find(|l| l.compte_numero == "411000")
            .unwrap()
            .debit_centimes,
        13_550
    );

    // Balance âgée : à 15 jours, tout est à moins de 30 jours ; à 97 jours, tout dépasse 90 jours ; le brouillard n'y est pas.
    let ag = ent
        .cg_balance_agee_a(c.etab, c.sec, SEC, c.exercice, d(2026, 10, 20))
        .await
        .unwrap();
    assert_eq!(ag.creances.len(), 1);
    assert!(ag.dettes.is_empty());
    assert_eq!(ag.creances[0].tiers_numero, fam.numero);
    assert_eq!(
        (
            ag.creances[0].jusqu_a_30_centimes,
            ag.total_creances_centimes
        ),
        (13_550, 13_550)
    );
    let ag = ent
        .cg_balance_agee_a(c.etab, c.sec, SEC, c.exercice, d(2027, 1, 10))
        .await
        .unwrap();
    assert_eq!(
        (
            ag.creances[0].plus_de_90_centimes,
            ag.creances[0].total_centimes
        ),
        (13_550, 13_550)
    );
    // Avant toute facture : rien.
    assert!(ent
        .cg_balance_agee_a(c.etab, c.sec, SEC, c.exercice, d(2026, 9, 30))
        .await
        .unwrap()
        .creances
        .is_empty());
}

/// La clôture écrit des à-nouveaux sur le 512 : le solde de banque de la trésorerie ne change pas.
#[tokio::test]
async fn cloture_ne_double_pas_le_solde_de_banque() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["tresorerie.gerer"]).await;
    banque(&ent, &c, 100_000).await;
    let od = ent
        .cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &SaisirOdBody {
                journal_code: None,
                date_ecriture: d(2026, 10, 5),
                date_piece: None,
                piece_ref: Some("R-1".into()),
                libelle: "Recette".into(),
                lignes: vec![lod("512000", 50_000, 0), lod("706100", 0, 50_000)],
            },
            t(9, 12),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![od.id],
        },
        t(9, 13),
    )
    .await
    .unwrap();
    ent.cg_ouvrir_exercice_a(
        c.etab,
        c.sec,
        SEC,
        &OuvrirExerciceBody {
            du: d(2027, 9, 1),
            au: d(2028, 8, 31),
        },
        t(9, 14),
    )
    .await
    .unwrap();
    let ex = ent
        .cg_exercices_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == c.exercice)
        .unwrap();
    for p in &ex.periodes {
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p.id, t(9, 15))
            .await
            .unwrap();
    }
    let avant = ent
        .cg_comptes_bancaires_a(c.etab, c.sec, SEC)
        .await
        .unwrap()[0]
        .solde_comptable_centimes;
    assert_eq!(avant, 150_000);
    ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 16))
        .await
        .unwrap();
    assert_eq!(
        ent.cg_comptes_bancaires_a(c.etab, c.sec, SEC)
            .await
            .unwrap()[0]
            .solde_comptable_centimes,
        avant
    );
}

/// Immobilisations, subventions et fonds dédiés (§15, migration 2974) : droits, plan linéaire sans dérive, dotations proposées en
/// brouillard (idempotentes, validables), plan figé, sortie, quote-part de subvention, fonds dédiés.
#[tokio::test]
async fn immobilisations_dotations_subventions_fonds_dedies() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["immobilisations.gerer"]).await;
    donner(&ent, c.etab, c.compta, &["immobilisations.lire"]).await;
    let nouveau =
        |libelle: &str, categorie: &str, cout: i64, duree: Option<i32>| CreerImmobilisationBody {
            libelle: libelle.into(),
            categorie: categorie.into(),
            mise_en_service: d(2026, 9, 1),
            cout_centimes: cout,
            duree_mois: duree,
            section_id: None,
            facture_ref: Some("FF-2026-001".into()),
            bien_id: None,
            subvention_id: None,
        };

    // Droits : la lecture n'autorise pas la gestion ; un professeur n'a rien.
    let corps = nouveau("Vidéoprojecteur", "informatique", 1_200_000, Some(36));
    assert!(matches!(
        ent.cg_creer_immobilisation_a(c.etab, c.compta, COMPTA, &corps, t(9, 20))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.cg_immobilisations_a(c.etab, cast.prof.user_id, "prof")
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.cg_immobilisations_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap();
    // Saisies refusées.
    invalide(
        ent.cg_creer_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            &nouveau(" ", "informatique", 100, Some(12)),
            t(9, 20),
        )
        .await,
    );
    invalide(
        ent.cg_creer_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            &nouveau("X", "terrain", 100, Some(12)),
            t(9, 20),
        )
        .await,
    );
    invalide(
        ent.cg_creer_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            &nouveau("X", "informatique", 0, Some(12)),
            t(9, 20),
        )
        .await,
    );
    invalide(
        ent.cg_creer_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            &nouveau("X", "informatique", 100, Some(601)),
            t(9, 20),
        )
        .await,
    );

    let a = ent
        .cg_creer_immobilisation_a(c.etab, c.sec, SEC, &corps, t(9, 20))
        .await
        .unwrap();
    assert_eq!(
        (
            a.numero.as_str(),
            a.compte_immobilisation.as_str(),
            a.compte_amortissement.as_str()
        ),
        ("I000001", "218300", "281830")
    );
    assert_eq!(
        (a.mode.as_str(), a.valeur_nette_centimes),
        ("lineaire", 1_200_000)
    );
    let terrain = ent
        .cg_creer_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            &nouveau("Mobilier de salle", "mobilier", 500_000, None),
            t(9, 20),
        )
        .await
        .unwrap();
    assert_eq!(
        (terrain.numero.as_str(), terrain.mode.as_str()),
        ("I000002", "non_amorti")
    );

    // Plan : un tiers par an, la somme égale le coût (30/360 par cumul arrondi).
    let plan = ent
        .cg_plan_amortissement_a(c.etab, c.compta, COMPTA, a.id)
        .await
        .unwrap();
    assert_eq!(plan.lignes.len(), 1);
    assert_eq!(
        (
            plan.lignes[0].dotation_centimes,
            plan.lignes[0].valeur_nette_centimes
        ),
        (400_000, 800_000)
    );

    // Dotations : une écriture en brouillard par bien amorti, répartie sur « administration » ; idempotent.
    assert!(matches!(
        ent.cg_proposer_dotations_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 21))
            .await,
        Err(EntDbError::Forbidden)
    ));
    invalide(
        ent.cg_proposer_dotations_a(c.etab, c.sec, SEC, Uuid::new_v4(), t(9, 21))
            .await,
    );
    let r = ent
        .cg_proposer_dotations_a(c.etab, c.sec, SEC, c.exercice, t(9, 21))
        .await
        .unwrap();
    assert_eq!(r.proposees.len(), 1);
    assert_eq!(
        (
            r.proposees[0].objet.as_str(),
            r.proposees[0].nature.as_str(),
            r.proposees[0].montant_centimes
        ),
        ("I000001", "dotation", 400_000)
    );
    let e = ent
        .cg_ecriture_a(c.etab, c.sec, SEC, r.proposees[0].ecriture_id)
        .await
        .unwrap();
    assert_eq!(
        (e.etat.as_str(), e.origine_type.as_deref(), e.total_centimes),
        ("brouillard", Some("dotation_amortissement"), 400_000)
    );
    assert!(e
        .lignes
        .iter()
        .any(|l| l.compte_numero == "681100" && l.debit_centimes == 400_000));
    assert!(e
        .lignes
        .iter()
        .any(|l| l.compte_numero == "281830" && l.credit_centimes == 400_000));
    let r2 = ent
        .cg_proposer_dotations_a(c.etab, c.sec, SEC, c.exercice, t(9, 22))
        .await
        .unwrap();
    assert_eq!((r2.proposees.len(), r2.deja_proposees), (0, 1));
    // Le comptable valide : la ligne 681100 est déjà répartie, la validation passe.
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![e.id],
        },
        t(9, 23),
    )
    .await
    .unwrap();
    let liste = ent.cg_immobilisations_a(c.etab, c.sec, SEC).await.unwrap();
    let a_apres = liste.iter().find(|i| i.id == a.id).unwrap();
    assert_eq!(
        (
            a_apres.amorti_propose_centimes,
            a_apres.valeur_nette_centimes
        ),
        (400_000, 800_000)
    );
    assert_eq!(plan_ecriture(&ent, &c, a.id).await, Some(e.id));
    // Plan figé par la dotation (garde de base) ; un bien ne se supprime pas ; l'amortissement est en ajout seul.
    let m = sql_echoue(
        &ent,
        &format!(
            "UPDATE ent_cg_immobilisation SET cout_centimes = 1 WHERE id = '{}'",
            a.id
        ),
    )
    .await;
    assert!(m.contains("plan figé"), "{m}");
    assert!(sql_echoue(
        &ent,
        &format!(
            "DELETE FROM ent_cg_immobilisation WHERE id = '{}'",
            terrain.id
        )
    )
    .await
    .contains("ne se supprime pas"));
    assert!(sql_echoue(
        &ent,
        "UPDATE ent_cg_amortissement SET dotation_centimes = 1"
    )
    .await
    .contains("ajout seul"));

    // Sortie : cession avec prix, une seule fois ; une dotation postérieure à la sortie empêche l'enregistrement.
    let sortie = SortirImmobilisationBody {
        date_sortie: d(2026, 6, 1),
        motif: "rebut".into(),
        prix_cession_centimes: None,
    };
    invalide(
        ent.cg_sortir_immobilisation_a(c.etab, c.sec, SEC, a.id, &sortie, t(10, 0))
            .await,
    ); // avant la mise en service
    let sortie = SortirImmobilisationBody {
        date_sortie: d(2027, 3, 1),
        ..sortie
    };
    en_conflit(
        ent.cg_sortir_immobilisation_a(c.etab, c.sec, SEC, a.id, &sortie, t(10, 0))
            .await,
    ); // dotation de 12 mois déjà proposée
    invalide(
        ent.cg_sortir_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            terrain.id,
            &SortirImmobilisationBody {
                motif: "cession".into(),
                ..sortie.clone()
            },
            t(10, 0),
        )
        .await,
    ); // prix manquant
    invalide(
        ent.cg_sortir_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            terrain.id,
            &SortirImmobilisationBody {
                prix_cession_centimes: Some(5),
                ..sortie.clone()
            },
            t(10, 0),
        )
        .await,
    ); // prix hors cession
    let s = ent
        .cg_sortir_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            terrain.id,
            &SortirImmobilisationBody {
                motif: "cession".into(),
                prix_cession_centimes: Some(120_000),
                ..sortie.clone()
            },
            t(10, 0),
        )
        .await
        .unwrap();
    assert_eq!(
        (s.sortie_motif.as_deref(), s.prix_cession_centimes),
        (Some("cession"), Some(120_000))
    );
    en_conflit(
        ent.cg_sortir_immobilisation_a(c.etab, c.sec, SEC, terrain.id, &sortie, t(10, 0))
            .await,
    );

    // Subvention d'investissement : reçue en deux fois (écritures 512 / 131), jamais au-delà du notifié, liée à un bien.
    let sub = |nature: &str, m: i64| CreerSubventionBody {
        objet: "Région : équipement numérique".into(),
        nature: nature.into(),
        publique: true,
        montant_centimes: m,
        notifiee_le: d(2026, 9, 15),
        financeur_tiers_id: None,
    };
    invalide(
        ent.cg_creer_subvention_a(c.etab, c.sec, SEC, &sub("autre", 100), t(10, 1))
            .await,
    );
    invalide(
        ent.cg_creer_subvention_a(c.etab, c.sec, SEC, &sub("investissement", 0), t(10, 1))
            .await,
    );
    invalide(
        ent.cg_creer_subvention_a(
            c.etab,
            c.sec,
            SEC,
            &CreerSubventionBody {
                financeur_tiers_id: Some(Uuid::new_v4()),
                ..sub("investissement", 100)
            },
            t(10, 1),
        )
        .await,
    );
    let s_inv = ent
        .cg_creer_subvention_a(
            c.etab,
            c.sec,
            SEC,
            &sub("investissement", 600_000),
            t(10, 1),
        )
        .await
        .unwrap();
    assert_eq!(s_inv.numero, "S000001");
    let s_fct = ent
        .cg_creer_subvention_a(
            c.etab,
            c.sec,
            SEC,
            &sub("fonctionnement", 300_000),
            t(10, 1),
        )
        .await
        .unwrap();
    let recu = |m: i64| RecevoirSubventionBody {
        montant_centimes: m,
        date_reception: d(2026, 10, 1),
        piece_ref: "RB-2026-10".into(),
    };
    invalide(
        ent.cg_recevoir_subvention_a(
            c.etab,
            c.sec,
            SEC,
            s_inv.id,
            &RecevoirSubventionBody {
                piece_ref: " ".into(),
                ..recu(1)
            },
            t(10, 2),
        )
        .await,
    );
    let apres = ent
        .cg_recevoir_subvention_a(c.etab, c.sec, SEC, s_inv.id, &recu(400_000), t(10, 2))
        .await
        .unwrap();
    assert_eq!(apres.recue_centimes, 400_000);
    en_conflit(
        ent.cg_recevoir_subvention_a(c.etab, c.sec, SEC, s_inv.id, &recu(200_001), t(10, 2))
            .await,
    );
    ent.cg_recevoir_subvention_a(c.etab, c.sec, SEC, s_inv.id, &recu(200_000), t(10, 2))
        .await
        .unwrap();
    let encaissements: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_ecriture WHERE etablissement_id = $1 AND origine_type = 'subvention_investissement_recue'",
    )
    .bind(c.etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(encaissements, 2);
    // Une subvention de fonctionnement n'écrit rien ; le montant et la nature ne changent plus (garde de base).
    ent.cg_recevoir_subvention_a(c.etab, c.sec, SEC, s_fct.id, &recu(100_000), t(10, 2))
        .await
        .unwrap();
    assert!(sql_echoue(
        &ent,
        &format!(
            "UPDATE ent_cg_subvention SET montant_centimes = 1 WHERE id = '{}'",
            s_inv.id
        )
    )
    .await
    .contains("ne changent pas"));
    // Un bien ne se finance pas par une subvention de fonctionnement.
    invalide(
        ent.cg_creer_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            &CreerImmobilisationBody {
                subvention_id: Some(s_fct.id),
                ..nouveau("Tableau", "materiel", 100_000, Some(60))
            },
            t(10, 3),
        )
        .await,
    );

    // Quote-part : le bien finance (coût 6 000 €, 24 mois, subvention de 6 000 € : 100 %) rend la moitié de la subvention en 1 an.
    let finance = ent
        .cg_creer_immobilisation_a(
            c.etab,
            c.sec,
            SEC,
            &CreerImmobilisationBody {
                mise_en_service: d(2026, 9, 1),
                subvention_id: Some(s_inv.id),
                ..nouveau("Classe mobile", "materiel", 600_000, Some(24))
            },
            t(10, 3),
        )
        .await
        .unwrap();
    let r3 = ent
        .cg_proposer_dotations_a(c.etab, c.sec, SEC, c.exercice, t(10, 4))
        .await
        .unwrap();
    assert_eq!(r3.proposees.len(), 2, "{r3:?}");
    let dot = r3
        .proposees
        .iter()
        .find(|p| p.nature == "dotation")
        .unwrap();
    let qp = r3
        .proposees
        .iter()
        .find(|p| p.nature == "quote_part")
        .unwrap();
    assert_eq!(
        (dot.objet.as_str(), dot.montant_centimes),
        (finance.numero.as_str(), 300_000)
    );
    assert_eq!(
        (qp.objet.as_str(), qp.montant_centimes),
        ("S000001", 300_000)
    );
    let e = ent
        .cg_ecriture_a(c.etab, c.sec, SEC, qp.ecriture_id)
        .await
        .unwrap();
    assert!(e
        .lignes
        .iter()
        .any(|l| l.compte_numero == "139000" && l.debit_centimes == 300_000));
    assert!(e
        .lignes
        .iter()
        .any(|l| l.compte_numero == "777000" && l.credit_centimes == 300_000));
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![e.id, dot.ecriture_id],
        },
        t(10, 5),
    )
    .await
    .unwrap();
    let subs = ent
        .cg_subventions_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap();
    assert_eq!(
        subs.iter()
            .find(|x| x.id == s_inv.id)
            .map(|x| x.reprise_centimes),
        Some(300_000)
    );

    // Fonds dédiés : subvention de fonctionnement seulement, report borné par le montant, repris l'année suivante.
    let fonds = |sid: Uuid, m: i64| FondsDedieBody {
        subvention_id: sid,
        exercice_id: c.exercice,
        report_centimes: m,
    };
    invalide(
        ent.cg_poser_fonds_dedie_a(c.etab, c.sec, SEC, &fonds(s_inv.id, 100), t(10, 6))
            .await,
    );
    invalide(
        ent.cg_poser_fonds_dedie_a(c.etab, c.sec, SEC, &fonds(s_fct.id, 300_001), t(10, 6))
            .await,
    );
    assert!(matches!(
        ent.cg_poser_fonds_dedie_a(c.etab, c.compta, COMPTA, &fonds(s_fct.id, 100), t(10, 6))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let f = ent
        .cg_poser_fonds_dedie_a(c.etab, c.sec, SEC, &fonds(s_fct.id, 120_000), t(10, 6))
        .await
        .unwrap();
    assert_eq!((f.report_centimes, f.emploi_centimes), (120_000, 0));
    let f = ent
        .cg_poser_fonds_dedie_a(c.etab, c.sec, SEC, &fonds(s_fct.id, 90_000), t(10, 6))
        .await
        .unwrap();
    assert_eq!(f.report_centimes, 90_000);
    let suivant = ent
        .cg_ouvrir_exercice_a(
            c.etab,
            c.sec,
            SEC,
            &OuvrirExerciceBody {
                du: d(2027, 9, 1),
                au: d(2028, 8, 31),
            },
            t(10, 7),
        )
        .await
        .unwrap();
    let l = ent
        .cg_fonds_dedies_a(c.etab, c.compta, COMPTA, suivant.id)
        .await
        .unwrap();
    assert_eq!(
        (l.len(), l[0].emploi_centimes, l[0].report_centimes),
        (1, 90_000, 0)
    );

    // Dotation erronée : figée tant qu'elle est en vigueur, puis annulée (écriture validée contrepassée, quote-part comprise),
    // le bien corrigé et la dotation proposée de nouveau.
    let correction = CorrigerImmobilisationBody {
        cout_centimes: 800_000,
        mise_en_service: finance.mise_en_service,
        duree_mois: finance.duree_mois,
    };
    en_conflit(
        ent.cg_corriger_immobilisation_a(c.etab, c.sec, SEC, finance.id, &correction, t(10, 8))
            .await,
    );
    let annulation = AnnulerDotationBody {
        motif: "coût erroné".into(),
    };
    invalide(
        ent.cg_annuler_dotation_a(
            c.etab,
            c.sec,
            SEC,
            finance.id,
            c.exercice,
            &AnnulerDotationBody { motif: " ".into() },
            t(10, 8),
        )
        .await,
    );
    let apres = ent
        .cg_annuler_dotation_a(
            c.etab,
            c.sec,
            SEC,
            finance.id,
            c.exercice,
            &annulation,
            t(10, 8),
        )
        .await
        .unwrap();
    assert_eq!(apres.amorti_propose_centimes, 0);
    let subs = ent
        .cg_subventions_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap();
    assert_eq!(
        subs.iter()
            .find(|x| x.id == s_inv.id)
            .map(|x| x.reprise_centimes),
        Some(0)
    );
    invalide(
        ent.cg_annuler_dotation_a(
            c.etab,
            c.sec,
            SEC,
            finance.id,
            c.exercice,
            &annulation,
            t(10, 8),
        )
        .await,
    );
    let corrige = ent
        .cg_corriger_immobilisation_a(c.etab, c.sec, SEC, finance.id, &correction, t(10, 8))
        .await
        .unwrap();
    assert_eq!(corrige.cout_centimes, 800_000);
    let r4 = ent
        .cg_proposer_dotations_a(c.etab, c.sec, SEC, c.exercice, t(10, 9))
        .await
        .unwrap();
    assert!(r4
        .proposees
        .iter()
        .any(|p| p.objet == finance.numero && p.montant_centimes == 400_000));
    // Une écriture encore en brouillard est supprimée.
    let apres = ent
        .cg_annuler_dotation_a(
            c.etab,
            c.sec,
            SEC,
            finance.id,
            c.exercice,
            &annulation,
            t(10, 9),
        )
        .await
        .unwrap();
    assert_eq!(apres.amorti_propose_centimes, 0);
    assert!(sql_echoue(&ent, "DELETE FROM ent_cg_amortissement")
        .await
        .contains("ajout seul"));

    // Annulation après la fin de l'exercice, le suivant ouvert : la contrepassation reste dans l'exercice de la dotation, et les
    // quotes-parts d'un exercice postérieur ne comptent pas comme déjà virées.
    let r5 = ent
        .cg_proposer_dotations_a(c.etab, c.sec, SEC, c.exercice, t(10, 10))
        .await
        .unwrap();
    let ids: Vec<Uuid> = r5.proposees.iter().map(|p| p.ecriture_id).collect();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody { ecriture_ids: ids },
        t(10, 10),
    )
    .await
    .unwrap();
    ent.cg_proposer_dotations_a(c.etab, c.sec, SEC, suivant.id, t(10, 11))
        .await
        .unwrap();
    let apres_fin = d(2027, 10, 15).and_hms_opt(10, 0, 0).unwrap().and_utc();
    let dotations = |bal: Vec<BalanceLigneDto>| {
        bal.iter()
            .find(|l| l.compte_numero == "681100")
            .map_or(0, |l| l.debit_centimes - l.credit_centimes)
    };
    let avant = dotations(
        ent.cg_balance_a(c.etab, c.compta, COMPTA, c.exercice)
            .await
            .unwrap(),
    );
    ent.cg_annuler_dotation_a(
        c.etab,
        c.sec,
        SEC,
        finance.id,
        c.exercice,
        &annulation,
        apres_fin,
    )
    .await
    .unwrap();
    assert_eq!(
        dotations(
            ent.cg_balance_a(c.etab, c.compta, COMPTA, c.exercice)
                .await
                .unwrap()
        ),
        avant - 400_000
    );
    assert_eq!(
        dotations(
            ent.cg_balance_a(c.etab, c.compta, COMPTA, suivant.id)
                .await
                .unwrap()
        ),
        0
    );
    let r6 = ent
        .cg_proposer_dotations_a(c.etab, c.sec, SEC, c.exercice, apres_fin)
        .await
        .unwrap();
    assert!(
        r6.proposees
            .iter()
            .any(|p| p.nature == "quote_part" && p.montant_centimes > 0),
        "{r6:?}"
    );
}

async fn plan_ecriture(ent: &PgEnt, c: &Cg, immo: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT ecriture_id FROM ent_cg_amortissement WHERE etablissement_id = $1 AND immobilisation_id = $2 AND annule_le IS NULL")
        .bind(c.etab)
        .bind(immo)
        .fetch_optional(ent.pool_verif())
        .await
        .unwrap()
}

async fn clore_periodes(
    ent: &PgEnt,
    c: &Cg,
    exercice: Uuid,
    combien: usize,
    instant: chrono::DateTime<chrono::Utc>,
) {
    let ex = ent
        .cg_exercices_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == exercice)
        .unwrap();
    for p in ex.periodes.iter().take(combien) {
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p.id, instant)
            .await
            .unwrap();
    }
}

/// À-nouveaux des tiers ligne à ligne (pièce, échéance), lettrage à cheval sur la clôture, exercice clos figé, états datés au
/// premier jour de l'exercice.
#[tokio::test]
async fn a_nouveaux_des_tiers_ligne_a_ligne() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(&ent, c.etab, c.sec, &["tresorerie.lire"]).await;
    let fam = tiers(&ent, &c, "famille", Some(c.fin_compte)).await;
    jeu_lettrage(&ent, &c, &fam).await;
    let four = tiers(&ent, &c, "fournisseur", None).await;
    let od = |compte: &str, tiers_id, debit, credit, echeance| LigneOdBody {
        compte_numero: compte.into(),
        section_activite_id: None,
        tiers_id,
        libelle: None,
        debit_centimes: debit,
        credit_centimes: credit,
        echeance,
    };
    let e = ent
        .cg_saisir_od_a(
            c.etab,
            c.sec,
            SEC,
            &SaisirOdBody {
                journal_code: None,
                date_ecriture: d(2026, 11, 3),
                date_piece: None,
                piece_ref: Some("F-700".into()),
                libelle: "Voyage".into(),
                lignes: vec![
                    od("606100", None, 700, 0, None),
                    od("401000", Some(four.id), 0, 700, Some(d(2027, 1, 15))),
                ],
            },
            t(9, 14),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![e.id],
        },
        t(9, 16),
    )
    .await
    .unwrap();
    let l = lignes_411(&ent, &c, &fam, "non_lettrees").await;
    let f1 = ligne_de(&l, 10_000, 0).ligne_id;
    let f2 = ligne_de(&l, 50_00, 0).ligne_id;
    let e1 = ligne_de(&l, 0, 10_000).ligne_id;
    let lettrer = |ids: Vec<Uuid>| LettrerBody { ligne_ids: ids };
    let interne = ent
        .cg_lettrer_a(c.etab, c.sec, SEC, &lettrer(vec![f1, e1]), t(9, 17))
        .await
        .unwrap();

    let suivant = ent
        .cg_ouvrir_exercice_a(
            c.etab,
            c.sec,
            SEC,
            &OuvrirExerciceBody {
                du: d(2027, 9, 1),
                au: d(2028, 8, 31),
            },
            t(9, 18),
        )
        .await
        .unwrap();
    // L'exercice précédent se clôt d'abord.
    let pre = ent
        .cg_preparer_cloture_a(c.etab, c.compta, COMPTA, suivant.id)
        .await
        .unwrap();
    assert!(pre
        .controles
        .iter()
        .any(|x| x.code == "exercice_precedent" && !x.ok));
    // Un règlement de N+1 lettré avec une facture de N avant la clôture de N.
    let reg = ent
        .cg_comptabiliser(
            c.etab,
            c.sec,
            &encaissement(Uuid::new_v4(), d(2027, 9, 5), fam.id, 50_00, "REG-N1"),
            false,
            t(9, 19),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![reg.id],
        },
        t(9, 19),
    )
    .await
    .unwrap();
    let l = lignes_411(&ent, &c, &fam, "non_lettrees").await;
    let p = l
        .iter()
        .find(|x| x.credit_centimes == 50_00)
        .unwrap()
        .ligne_id;
    let a_cheval = ent
        .cg_lettrer_a(c.etab, c.sec, SEC, &lettrer(vec![f2, p]), t(9, 20))
        .await
        .unwrap();
    // La première période de N+1 est déjà close : les à-nouveaux sont datés d'octobre.
    clore_periodes(&ent, &c, suivant.id, 1, t(9, 21)).await;
    clore_periodes(&ent, &c, c.exercice, usize::MAX, t(9, 22)).await;
    ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 23))
        .await
        .unwrap();

    let tous = lignes_411(&ent, &c, &fam, "toutes").await;
    let an: Vec<&LigneLettrableDto> = tous
        .iter()
        .filter(|x| x.date_ecriture >= d(2027, 10, 1))
        .collect();
    // Non lettrée : l'avance de 30 € ; lettrée à cheval : la facture de 50 €.
    assert_eq!(an.len(), 2, "{an:?}");
    let dettes = ent
        .cg_lignes_lettrables_a(
            c.etab,
            c.sec,
            SEC,
            "401000",
            Some(four.numero.as_str()),
            "non_lettrees",
        )
        .await
        .unwrap();
    let voyage = dettes
        .iter()
        .find(|x| x.date_ecriture >= d(2027, 10, 1))
        .unwrap();
    assert_eq!(voyage.credit_centimes, 700);
    assert_eq!(voyage.echeance, Some(d(2027, 1, 15)));
    assert!(
        voyage
            .libelle
            .as_deref()
            .is_some_and(|x| x.contains("F-700")),
        "{voyage:?}"
    );
    let avance = an.iter().find(|x| x.credit_centimes == 30_00).unwrap();
    assert_eq!(avance.echeance, Some(d(2026, 10, 13)));
    assert!(
        avance
            .libelle
            .as_deref()
            .is_some_and(|x| x.contains("REG-2")),
        "{avance:?}"
    );
    let reportee = an.iter().find(|x| x.debit_centimes == 50_00).unwrap();
    assert_eq!(
        reportee.lettrage_code.as_deref(),
        Some(a_cheval.code.as_str())
    );

    // La balance âgée de N+1 ouvre au premier jour, même avant la date d'écriture des à-nouveaux.
    let agee = ent
        .cg_balance_agee_a(c.etab, c.compta, COMPTA, suivant.id, d(2027, 9, 15))
        .await
        .unwrap();
    assert_eq!(
        (agee.total_creances_centimes, agee.total_dettes_centimes),
        (-30_00, 700),
        "{agee:?}"
    );

    // Exercice clos : ni lettrage ni délettrage.
    let l = lignes_411(&ent, &c, &fam, "non_lettrees").await;
    let closes: Vec<Uuid> = l
        .iter()
        .filter(|x| x.date_ecriture < d(2027, 9, 1))
        .map(|x| x.ligne_id)
        .collect();
    assert_eq!(closes.len(), 1);
    let avance_reportee = l
        .iter()
        .find(|x| x.date_ecriture >= d(2027, 9, 1) && x.credit_centimes == 30_00)
        .unwrap()
        .ligne_id;
    en_conflit(
        ent.cg_lettrer_a(
            c.etab,
            c.sec,
            SEC,
            &lettrer(vec![closes[0], avance_reportee]),
            t(9, 23),
        )
        .await,
    );
    let motif = DelettrerBody {
        motif: "erreur de lettrage".into(),
    };
    en_conflit(
        ent.cg_delettrer_a(c.etab, c.compta, COMPTA, interne.id, &motif, t(9, 23))
            .await,
    );

    // Le prévisionnel ne compte pas deux fois l'échéance reportée.
    let prev = ent
        .cg_previsionnel_a(c.etab, c.sec, SEC, 12, t(9, 23))
        .await
        .unwrap();
    let (clients, fournisseurs) = prev.semaines.iter().fold((0, 0), |a, s| {
        (
            a.0 + s.encaissements_clients_centimes,
            a.1 + s.decaissements_fournisseurs_centimes,
        )
    });
    assert_eq!((clients, fournisseurs), (-30_00, -700), "{prev:?}");
}

/// CG1 : les schémas comptables se consultent (versions, lignes, comptes) par qui lit la comptabilité, jamais sans ce droit.
#[tokio::test]
async fn les_schemas_comptables_se_consultent() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let schemas = ent.cg_schemas_a(c.etab, c.compta, COMPTA).await.unwrap();
    assert!(
        !schemas.is_empty(),
        "les schémas livrés sont posés avec l'entité"
    );
    for s in &schemas {
        assert!(
            s.lignes.len() >= 2,
            "{} : une écriture a au moins deux lignes",
            s.type_fait
        );
        assert!(s.lignes.iter().all(|l| l.sens == "D" || l.sens == "C"));
        assert!(s
            .lignes
            .iter()
            .all(|l| (l.source_compte == "fixe") == l.compte_numero.is_some()));
    }
    // Les versions d'un même fait se suivent, la plus récente d'abord.
    for paire in schemas.windows(2) {
        if paire[0].type_fait == paire[1].type_fait {
            assert!(paire[0].version > paire[1].version);
        }
    }
    interdit(ent.cg_schemas_a(c.etab, cast.prof.user_id, "prof").await);
}

/// CG8b (CGA-301) : le régime de chaque fonction est celui du doublon par défaut, change sur décision motivée de qui paramètre,
/// garde son historique et refuse l'inconnu, le vide et le régime déjà en vigueur.
#[tokio::test]
async fn les_regimes_du_doublon_se_decident() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let decider = |fonction: &str, regime: &str, motif: &str| DecideRegimeBody {
        fonction: fonction.into(),
        regime: regime.into(),
        motif: motif.into(),
    };
    let avant = ent.cg_regimes_a(c.etab, c.compta, COMPTA).await.unwrap();
    assert_eq!(avant.len(), 5);
    let caisse = |l: &[RegimeFonctionDto]| {
        l.iter()
            .find(|r| r.fonction == "rapprochement_caisse")
            .cloned()
            .unwrap()
    };
    if caisse(&avant).par_defaut {
        assert_eq!(caisse(&avant).regime, "parallele");
    }
    interdit(
        ent.cg_decider_regime_a(
            c.etab,
            c.compta,
            COMPTA,
            &decider("rapprochement_caisse", "reel", "Bascule décidée"),
            t(9, 1),
        )
        .await,
    );
    invalide(
        ent.cg_decider_regime_a(
            c.etab,
            c.sec,
            SEC,
            &decider("inconnue", "reel", "Bascule décidée"),
            t(9, 1),
        )
        .await,
    );
    invalide(
        ent.cg_decider_regime_a(
            c.etab,
            c.sec,
            SEC,
            &decider("rapprochement_caisse", "auto", "Bascule décidée"),
            t(9, 1),
        )
        .await,
    );
    invalide(
        ent.cg_decider_regime_a(
            c.etab,
            c.sec,
            SEC,
            &decider("rapprochement_caisse", "reel", "  "),
            t(9, 1),
        )
        .await,
    );
    let apres = ent
        .cg_decider_regime_a(
            c.etab,
            c.sec,
            SEC,
            &decider("rapprochement_caisse", "reel", "Bascule décidée en conseil"),
            t(9, 2),
        )
        .await
        .unwrap();
    let r = caisse(&apres);
    assert_eq!(
        (r.regime.as_str(), r.par_defaut, r.motif.as_deref()),
        ("reel", false, Some("Bascule décidée en conseil"))
    );
    en_conflit(
        ent.cg_decider_regime_a(
            c.etab,
            c.sec,
            SEC,
            &decider("rapprochement_caisse", "reel", "Encore"),
            t(9, 3),
        )
        .await,
    );
    let retour = ent
        .cg_decider_regime_a(
            c.etab,
            c.sec,
            SEC,
            &decider(
                "rapprochement_caisse",
                "parallele",
                "Retour à l'outil actuel",
            ),
            t(9, 4),
        )
        .await
        .unwrap();
    assert_eq!(caisse(&retour).regime, "parallele");
}

/// CG13a : constatés d'avance au prorata, second regard, arrêté, écriture post-arrêté, clôture avec extourne et livre scellé.
#[tokio::test]
async fn inventaire_arrete_extourne_et_livre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    let passer = PasserInventaireBody {
        nature: "cca".into(),
        commande_id: None,
        libelle: Some("Assurance 2027".into()),
        compte_numero: Some("616000".into()),
        contrepartie_numero: None,
        montant_centimes: Some(36_500),
        service_du: Some(d(2027, 1, 1)),
        service_au: Some(d(2027, 12, 31)),
        piece_ref: Some("POL-1".into()),
    };
    let inv = ent
        .cg_passer_inventaire_a(c.etab, c.sec, SEC, c.exercice, &passer, t(9, 13))
        .await
        .unwrap();
    assert_eq!(
        (
            inv.lignes.len(),
            inv.lignes[0].montant_centimes,
            inv.lignes[0].etat.as_str()
        ),
        (1, 12_200, "brouillard")
    );
    let ecriture = inv.lignes[0].ecriture_id;
    // Second regard : l'auteur ne valide pas sa ligne d'inventaire.
    en_conflit(
        ent.cg_valider_a(
            c.etab,
            c.sec,
            SEC,
            &ValiderBody {
                ecriture_ids: vec![ecriture],
            },
            t(9, 14),
        )
        .await,
    );
    en_conflit(
        ent.cg_arreter_comptes_a(
            c.etab,
            c.sec,
            SEC,
            c.exercice,
            &ArreterComptesBody {
                organe: "Conseil d'administration".into(),
                date_arrete: d(2027, 9, 30),
            },
            t(9, 14),
        )
        .await,
    );
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![ecriture],
        },
        t(9, 14),
    )
    .await
    .unwrap();
    ent.cg_arreter_comptes_a(
        c.etab,
        c.sec,
        SEC,
        c.exercice,
        &ArreterComptesBody {
            organe: "Conseil d'administration".into(),
            date_arrete: d(2027, 9, 30),
        },
        t(9, 15),
    )
    .await
    .unwrap();

    let l = |n: &str, dd, cc| LigneOdBody {
        compte_numero: n.into(),
        section_activite_id: None,
        tiers_id: None,
        libelle: None,
        debit_centimes: dd,
        credit_centimes: cc,
        echeance: None,
    };
    let od = SaisirOdBody {
        journal_code: None,
        date_ecriture: d(2027, 8, 20),
        date_piece: None,
        piece_ref: Some("P".into()),
        libelle: "correction".into(),
        lignes: vec![l("627000", 500, 0), l("512000", 0, 500)],
    };
    en_conflit(ent.cg_saisir_od_a(c.etab, c.sec, SEC, &od, t(9, 16)).await);
    // Contrepasser sur un exercice arrêté est refusé comme la saisie ordinaire.
    en_conflit(
        ent.cg_contrepasser_a(
            c.etab,
            c.compta,
            COMPTA,
            ecriture,
            &ContrepasserBody {
                motif: "erreur".into(),
                date: None,
            },
            t(9, 16),
        )
        .await,
    );
    let e = ent
        .cg_saisir_post_arrete_a(
            c.etab,
            c.sec,
            SEC,
            &PostArreteBody {
                motif: "frais oubliés".into(),
                ecriture: od,
            },
            t(9, 16),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![e.id],
        },
        t(9, 16),
    )
    .await
    .unwrap();

    let suivant = ent
        .cg_ouvrir_exercice_a(
            c.etab,
            c.sec,
            SEC,
            &OuvrirExerciceBody {
                du: d(2027, 9, 1),
                au: d(2028, 8, 31),
            },
            t(9, 16),
        )
        .await
        .unwrap();
    let ex = ent
        .cg_exercices_a(c.etab, c.compta, COMPTA)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == c.exercice)
        .unwrap();
    for p in &ex.periodes {
        ent.cg_cloturer_periode_a(c.etab, c.compta, COMPTA, p.id, t(9, 17))
            .await
            .unwrap();
    }
    ent.cg_cloturer_exercice_a(c.etab, c.sec, SEC, c.exercice, t(9, 18))
        .await
        .unwrap();
    // Extourné au premier jour suivant : 486 soldé et la charge revient sur le nouvel exercice.
    let bal = ent
        .cg_balance_a(c.etab, c.compta, COMPTA, suivant.id)
        .await
        .unwrap();
    let solde = |n: &str| {
        bal.iter()
            .find(|l| l.compte_numero == n)
            .map_or(0, |l| l.debit_centimes - l.credit_centimes)
    };
    assert_eq!((solde("486000"), solde("616000")), (0, 12_200));
    let livre = ent
        .cg_livre_inventaire_a(c.etab, c.compta, COMPTA, c.exercice)
        .await
        .unwrap();
    assert_eq!(livre.conforme_au_sceau, Some(true));
    assert!(livre
        .soldes
        .iter()
        .any(|s| s.compte_numero == "486000" && s.solde_centimes == 12_200));

    // CG13b : annexe, affectation du résultat et publication.
    donner(
        &ent,
        c.etab,
        c.compta,
        &["comptabilite.valider", "comptabilite.exporter"],
    )
    .await;
    let texte = ent_types::comptabilite::TexteAnnexeBody {
        rubrique: "effectif".into(),
        texte: "12 salariés".into(),
    };
    ent.cg_ecrire_annexe_a(c.etab, c.sec, SEC, c.exercice, &texte, t(9, 18))
        .await
        .unwrap();
    en_conflit(
        ent.cg_paquet_publication_a(c.etab, c.compta, COMPTA, c.exercice)
            .await,
    );
    let etat = ent
        .cg_generer_etats_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 19))
        .await
        .unwrap();
    ent.cg_figer_etats_a(c.etab, c.sec, SEC, etat.id, t(9, 19))
        .await
        .unwrap();
    en_conflit(
        ent.cg_ecrire_annexe_a(c.etab, c.sec, SEC, c.exercice, &texte, t(9, 19))
            .await,
    );
    let mut affecter = ent_types::comptabilite::AffecterResultatBody {
        organe: "Assemblée générale".into(),
        date_deliberation: d(2027, 12, 15),
        reference: "PV AG 2027".into(),
        lignes: vec![ent_types::comptabilite::LigneAffectationBody {
            compte_numero: "110000".into(),
            montant_centimes: 11_000,
        }],
    };
    assert!(ent
        .cg_affecter_resultat_a(c.etab, c.sec, SEC, c.exercice, &affecter, t(9, 20))
        .await
        .is_err());
    affecter.lignes[0].montant_centimes = 11_700;
    let a = ent
        .cg_affecter_resultat_a(c.etab, c.sec, SEC, c.exercice, &affecter, t(9, 20))
        .await
        .unwrap();
    assert_eq!(a.resultat_centimes, 11_700);
    assert_eq!(
        a.affectation.as_ref().map(|f| f.etat.as_str()),
        Some("brouillard")
    );
    en_conflit(
        ent.cg_affecter_resultat_a(c.etab, c.sec, SEC, c.exercice, &affecter, t(9, 20))
            .await,
    );
    let paquet = ent
        .cg_paquet_publication_a(c.etab, c.compta, COMPTA, c.exercice)
        .await
        .unwrap();
    assert!(
        paquet.contenu.contains("12 salariés") && paquet.contenu.contains("Assemblée générale")
    );
    // L'exercice suivant reprend le texte, et la contribution volontaire ne touche pas le résultat.
    let contribution = ent
        .cg_recenser_contribution_a(
            c.etab,
            c.sec,
            SEC,
            &ent_types::comptabilite::ContributionVolontaireBody {
                nature: "benevolat".into(),
                libelle: "Kermesse".into(),
                montant_centimes: 50_000,
                date: d(2027, 12, 20),
                piece_ref: "Feuille de présence".into(),
            },
            t(9, 21),
        )
        .await
        .unwrap();
    ent.cg_valider_a(
        c.etab,
        c.compta,
        COMPTA,
        &ValiderBody {
            ecriture_ids: vec![contribution.id],
        },
        t(9, 22),
    )
    .await
    .unwrap();
    let n1 = ent
        .cg_annexe_a(c.etab, c.compta, COMPTA, suivant.id)
        .await
        .unwrap();
    assert!(n1
        .textes
        .iter()
        .any(|x| x.rubrique == "effectif" && x.repris));
    // Emplois (86) et ressources (87) des contributions volontaires : des augmentations positives des deux côtés.
    assert_eq!(n1.contributions_volontaires.len(), 2);
    assert!(
        n1.contributions_volontaires
            .iter()
            .all(|v| v.augmentations_centimes == 50_000 && v.diminutions_centimes == 0),
        "{:?}",
        n1.contributions_volontaires
    );
}

#[tokio::test]
async fn reprise_des_immobilisations_et_colonne_n_moins_1() {
    use ent_types::comptabilite::*;
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre_cg(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.sec,
        &[
            "comptabilite.parametrer",
            "comptabilite.saisir",
            "comptabilite.valider",
            "immobilisations.gerer",
            "immobilisations.lire",
        ],
    )
    .await;
    let ligne = |numero: &str, debit: i64, credit: i64| LigneRepriseBody {
        compte_numero: numero.into(),
        tiers_numero: None,
        debit_centimes: debit,
        credit_centimes: credit,
    };
    ent.cg_reprendre_balance_a(
        c.etab,
        c.sec,
        SEC,
        c.exercice,
        &ReprendreBalanceBody {
            reference: "Balance au 31/08/2026".into(),
            total_debit_centimes: 1_200_000,
            total_credit_centimes: 1_200_000,
            lignes: vec![
                ligne("218300", 1_200_000, 0),
                ligne("281830", 0, 400_000),
                ligne("101000", 0, 800_000),
            ],
        },
        t(9, 10),
    )
    .await
    .unwrap();
    let bien = |cout: i64| ReprendreImmobilisationsBody {
        accepter_ecart: false,
        lignes: vec![LigneImmobilisationRepriseBody {
            libelle: "Parc informatique".into(),
            categorie: "informatique".into(),
            mise_en_service: d(2025, 9, 1),
            cout_centimes: cout,
            cumul_centimes: 400_000,
            duree_restante_mois: Some(24),
            facture_ref: None,
        }],
    };
    let refuse = ent
        .cg_reprendre_immobilisations_a(c.etab, c.sec, SEC, c.exercice, &bien(1_300_000), t(9, 11))
        .await
        .unwrap();
    assert_eq!(
        (refuse.nb_biens, refuse.ecarts.len()),
        (0, 1),
        "écart avec la balance : rien n'est enregistré"
    );
    let r = ent
        .cg_reprendre_immobilisations_a(c.etab, c.sec, SEC, c.exercice, &bien(1_200_000), t(9, 11))
        .await
        .unwrap();
    assert_eq!((r.nb_biens, r.ecarts.len()), (1, 0));
    let biens = ent.cg_immobilisations_a(c.etab, c.sec, SEC).await.unwrap();
    assert_eq!(
        (
            biens[0].amorti_propose_centimes,
            biens[0].valeur_nette_centimes
        ),
        (400_000, 800_000)
    );
    // 800 000 restants sur 24 mois : 400 000 par an.
    let plan = ent
        .cg_plan_amortissement_a(c.etab, c.sec, SEC, biens[0].id)
        .await
        .unwrap();
    assert_eq!(plan.lignes[0].dotation_centimes, 400_000);
    let rapport = ent
        .cg_proposer_dotations_a(c.etab, c.sec, SEC, c.exercice, t(9, 12))
        .await
        .unwrap();
    assert_eq!(rapport.proposees[0].montant_centimes, 400_000);

    let n1 = |montant: i64| BalanceN1Body {
        lignes: vec![
            LigneBalanceN1Body {
                compte_numero: "512000".into(),
                debit_centimes: montant,
                credit_centimes: 0,
            },
            LigneBalanceN1Body {
                compte_numero: "706100".into(),
                debit_centimes: 0,
                credit_centimes: montant,
            },
        ],
    };
    let mut bancal = n1(5);
    bancal.lignes.pop();
    assert!(ent
        .cg_saisir_balance_n1_a(c.etab, c.sec, SEC, c.exercice, &bancal, t(9, 13))
        .await
        .is_err());
    assert_eq!(
        ent.cg_saisir_balance_n1_a(c.etab, c.sec, SEC, c.exercice, &n1(90_000), t(9, 13))
            .await
            .unwrap(),
        2
    );
    let etats = ent
        .cg_generer_etats_a(c.etab, c.compta, COMPTA, c.exercice, t(9, 14))
        .await
        .unwrap();
    assert!(etats
        .lignes
        .iter()
        .any(|l| l.montant_n1_centimes == Some(90_000)));
}
