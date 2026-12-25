//! Socle 48 (comptabilité), lot CG4b suite : régie d'avances (feature `labo`, base locale ; sans `ENT_DATABASE_URL`, scénarios ignorés).
//!
//! | Règle | Test |
//! |---|---|
//! | CGA-170 avance, dépense justifiée, validation en charge, reconstitution ; écritures 543 / 512 / charge équilibrées | `regie_cycle_complet_et_ecritures` |
//! | CGA-187 justificatif sous 48 h : blocage des nouvelles dépenses, relances espacées, refus, régularisation, clôture | `regie_retard_relances_refus_et_cloture` |
//! | S-4815 plafond par dépense, espèces attendues, un seul fonds par régisseur, séparation des tâches, droits, isolation, garde-fous SQL | `regie_plafonds_droits_et_gardes` |

use super::*;
use crate::cahier::FichierDepot;
use crate::tests_agenda_ag0::labo;
use crate::tests_comptabilite_achats::{cadre_achats, Ach, DIR};
use crate::tests_paie_rh1::*;
use ent_types::comptabilite_regie::*;
use uuid::Uuid;

const CPE: &str = "cpe";

fn png() -> FichierDepot {
    FichierDepot {
        nom: "ticket.png".into(),
        mime_type: "image/png".into(),
        contenu: b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\0\x01\0\0\x05\0\x01\r\n-\xb4\0\0\0\0IEND\xaeB`\x82".to_vec(),
    }
}

fn depense(montant: i64, libelle: &str, jour: u32) -> SaisirDepenseBody {
    SaisirDepenseBody {
        date_depense: chrono::NaiveDate::from_ymd_opt(2026, 12, jour).unwrap(),
        montant_centimes: montant,
        libelle: libelle.into(),
        commercant: Some("Papeterie".into()),
        fichier: None,
    }
}

fn motif(m: &str) -> MotifBody {
    MotifBody { motif: m.into() }
}

fn mouvement(m: i64) -> MouvementBody {
    MouvementBody {
        montant_centimes: m,
        reference: None,
    }
}

/// Cadre : le secrétariat gère les régies (et la comptabilité), la CPE est régisseur désignée.
async fn cadre(ent: &PgEnt, cast: &crate::seed::LaboCast) -> (Ach, Uuid) {
    let c = cadre_achats(ent, cast, &["regie.gerer"], &[], &[]).await;
    donner(ent, c.etab, cast.cpe.user_id, &["regie.depenser"]).await;
    (c, cast.cpe.user_id)
}

async fn creer(ent: &PgEnt, c: &Ach, regisseur: Uuid, code: &str, plafond: i64) -> RegieDto {
    ent.cg_creer_regie_a(
        c.etab,
        c.sec,
        SEC,
        &CreerRegieBody {
            code: code.into(),
            libelle: "Petites dépenses de la vie scolaire".into(),
            regisseur_user_id: regisseur,
            plafond_avance_centimes: plafond,
            plafond_depense_centimes: None,
            delai_justificatif_heures: None,
        },
        t(14, 8),
    )
    .await
    .unwrap()
}

async fn solde_compte(ent: &PgEnt, c: &Ach, numero: &str) -> (i64, i64) {
    let b = ent
        .cg_balance_a(c.etab, c.sec, SEC, c.exercice)
        .await
        .unwrap();
    b.iter()
        .find(|l| l.compte_numero == numero)
        .map(|l| (l.debit_centimes, l.credit_centimes))
        .unwrap_or((0, 0))
}

#[tokio::test(flavor = "multi_thread")]
async fn regie_cycle_complet_et_ecritures() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, reg) = cadre(&ent, &cast).await;
    // Droits : la comptabilité sans regie.gerer ne crée rien ; un régisseur doit détenir regie.depenser.
    interdit(
        ent.cg_creer_regie_a(
            c.etab,
            c.compta,
            COMPTA,
            &CreerRegieBody {
                code: "VS".into(),
                libelle: "x".into(),
                regisseur_user_id: reg,
                plafond_avance_centimes: 1000,
                plafond_depense_centimes: None,
                delai_justificatif_heures: None,
            },
            t(14, 8),
        )
        .await,
    );
    invalide(
        ent.cg_creer_regie_a(
            c.etab,
            c.sec,
            SEC,
            &CreerRegieBody {
                code: "VS".into(),
                libelle: "x".into(),
                regisseur_user_id: cast.prof.user_id,
                plafond_avance_centimes: 50_000,
                plafond_depense_centimes: None,
                delai_justificatif_heures: None,
            },
            t(14, 8),
        )
        .await,
    );
    let r = creer(&ent, &c, reg, "vs", 50_000).await;
    assert_eq!(
        (
            r.code.as_str(),
            r.plafond_depense_centimes,
            r.delai_justificatif_heures,
            r.avance_consentie
        ),
        ("VS", 15_000, 48, false)
    );
    // Pas de dépense avant l'avance ; l'avance respecte le plafond et ne se consent qu'une fois.
    en_conflit(
        ent.cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(1_000, "Ruban adhésif", 14),
            None,
            t(14, 9),
        )
        .await,
    );
    en_conflit(
        ent.cg_regie_consentir_avance_a(c.etab, c.sec, SEC, r.id, &mouvement(50_001), t(14, 9))
            .await,
    );
    interdit(
        ent.cg_regie_consentir_avance_a(c.etab, reg, CPE, r.id, &mouvement(30_000), t(14, 9))
            .await,
    );
    let av = ent
        .cg_regie_consentir_avance_a(c.etab, c.sec, SEC, r.id, &mouvement(30_000), t(14, 9))
        .await
        .unwrap();
    assert_eq!(av.nature, "avance_initiale");
    en_conflit(
        ent.cg_regie_consentir_avance_a(c.etab, c.sec, SEC, r.id, &mouvement(1_000), t(14, 9))
            .await,
    );
    assert_eq!(solde_compte(&ent, &c, "543000").await, (30_000, 0));
    assert_eq!(solde_compte(&ent, &c, "512000").await, (0, 30_000));
    // Dépense de 40 € : à justifier, échéance 48 h plus tard, espèces attendues réduites.
    let d = ent
        .cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(4_000, "Ruban adhésif", 14),
            None,
            t(14, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            d.etat.as_str(),
            d.numero.as_str(),
            d.a_justificatif,
            d.en_retard
        ),
        ("a_justifier", "RD-2026-00001", false, false)
    );
    assert_eq!(d.echeance_justificatif, t(16, 10));
    let r1 = ent
        .cg_regie_a(c.etab, reg, CPE, r.id, t(14, 11))
        .await
        .unwrap();
    assert_eq!(
        (
            r1.especes_attendues_centimes,
            r1.en_attente_centimes,
            r1.solde_comptable_centimes,
            r1.nb_a_justifier
        ),
        (26_000, 4_000, 30_000, 1)
    );
    // Sans justificatif, pas de validation ; le justificatif ne se dépose que par le régisseur.
    en_conflit(
        ent.cg_valider_depense_regie_a(
            c.etab,
            c.sec,
            SEC,
            d.id,
            &ValiderDepenseBody {
                compte_charge_numero: "606400".into(),
            },
            t(14, 12),
        )
        .await,
    );
    interdit(
        ent.cg_deposer_justificatif_regie_a(c.etab, c.sec, SEC, d.id, png(), t(14, 12))
            .await,
    );
    assert!(matches!(
        ent.cg_deposer_justificatif_regie_a(
            c.etab,
            reg,
            CPE,
            d.id,
            FichierDepot {
                nom: "x.png".into(),
                mime_type: "image/png".into(),
                contenu: b"pas une image".to_vec()
            },
            t(14, 12)
        )
        .await,
        Err(EntDbError::Fichier(_))
    ));
    let d = ent
        .cg_deposer_justificatif_regie_a(c.etab, reg, CPE, d.id, png(), t(14, 12))
        .await
        .unwrap();
    assert_eq!(
        (d.etat.as_str(), d.a_justificatif, d.en_retard),
        ("a_valider", true, false)
    );
    assert_eq!(d.justificatif_mime.as_deref(), Some("image/png"));
    // Le régisseur ne valide pas ; le comptable valide en choisissant un compte de charge (classe 6, présent au plan).
    interdit(
        ent.cg_valider_depense_regie_a(
            c.etab,
            reg,
            CPE,
            d.id,
            &ValiderDepenseBody {
                compte_charge_numero: "606400".into(),
            },
            t(14, 13),
        )
        .await,
    );
    invalide(
        ent.cg_valider_depense_regie_a(
            c.etab,
            c.sec,
            SEC,
            d.id,
            &ValiderDepenseBody {
                compte_charge_numero: "512000".into(),
            },
            t(14, 13),
        )
        .await,
    );
    en_conflit(
        ent.cg_valider_depense_regie_a(
            c.etab,
            c.sec,
            SEC,
            d.id,
            &ValiderDepenseBody {
                compte_charge_numero: "699999".into(),
            },
            t(14, 13),
        )
        .await,
    );
    let d = ent
        .cg_valider_depense_regie_a(
            c.etab,
            c.sec,
            SEC,
            d.id,
            &ValiderDepenseBody {
                compte_charge_numero: "606400".into(),
            },
            t(14, 13),
        )
        .await
        .unwrap();
    assert_eq!(
        (d.etat.as_str(), d.compte_charge_numero.as_deref()),
        ("validee", Some("606400"))
    );
    assert!(d.ecriture_id.is_some());
    assert_eq!(solde_compte(&ent, &c, "606400").await, (4_000, 0));
    assert_eq!(solde_compte(&ent, &c, "543000").await, (30_000, 4_000));
    // Une dépense validée ne se refuse ni ne s'annule plus.
    en_conflit(
        ent.cg_refuser_depense_regie_a(c.etab, c.sec, SEC, d.id, &motif("erreur"), t(14, 14))
            .await,
    );
    en_conflit(
        ent.cg_annuler_depense_regie_a(c.etab, reg, CPE, d.id, &motif("erreur"), t(14, 14))
            .await,
    );
    // Reconstitution : au plus l'écart au plafond d'avance, ici 500 € − 260 € de solde comptable.
    let r2 = ent
        .cg_regie_a(c.etab, c.sec, SEC, r.id, t(14, 15))
        .await
        .unwrap();
    assert_eq!(
        (
            r2.solde_comptable_centimes,
            r2.a_reconstituer_centimes,
            r2.especes_attendues_centimes
        ),
        (26_000, 24_000, 26_000)
    );
    en_conflit(
        ent.cg_regie_reconstituer_a(c.etab, c.sec, SEC, r.id, &mouvement(24_001), t(14, 15))
            .await,
    );
    let rc = ent
        .cg_regie_reconstituer_a(c.etab, c.sec, SEC, r.id, &mouvement(4_000), t(14, 15))
        .await
        .unwrap();
    assert_eq!(rc.nature, "reconstitution");
    assert_eq!(solde_compte(&ent, &c, "543000").await, (34_000, 4_000));
    assert_eq!(solde_compte(&ent, &c, "512000").await, (0, 34_000));
    let m = ent
        .cg_regie_mouvements_a(c.etab, reg, CPE, r.id)
        .await
        .unwrap();
    assert_eq!(
        m.iter().map(|x| x.nature.as_str()).collect::<Vec<_>>(),
        ["avance_initiale", "reconstitution"]
    );
    // La balance reste équilibrée.
    let b = ent
        .cg_balance_a(c.etab, c.sec, SEC, c.exercice)
        .await
        .unwrap();
    assert_eq!(
        b.iter().map(|l| l.debit_centimes).sum::<i64>(),
        b.iter().map(|l| l.credit_centimes).sum::<i64>()
    );
    // Journal des gestes.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_geste WHERE etablissement_id = $1 AND action LIKE 'regie_%'",
    )
    .bind(c.etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(n >= 6, "gestes de régie journalisés : {n}");
}

#[tokio::test(flavor = "multi_thread")]
async fn regie_retard_relances_refus_et_cloture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, reg) = cadre(&ent, &cast).await;
    let r = creer(&ent, &c, reg, "VS", 40_000).await;
    ent.cg_regie_consentir_avance_a(c.etab, c.sec, SEC, r.id, &mouvement(40_000), t(14, 9))
        .await
        .unwrap();
    let d1 = ent
        .cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(2_500, "Craies", 14),
            None,
            t(14, 10),
        )
        .await
        .unwrap();
    // Avant l'échéance : aucune relance, la saisie reste possible.
    assert_eq!(
        ent.cg_relancer_retards_regie_a(c.etab, c.sec, SEC, t(15, 10))
            .await
            .unwrap()
            .nb_relancees,
        0
    );
    interdit(
        ent.cg_relancer_retards_regie_a(c.etab, reg, CPE, t(16, 11))
            .await,
    );
    let d2 = ent
        .cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(1_200, "Stylos", 15),
            None,
            t(15, 9),
        )
        .await
        .unwrap();
    // Après 48 h : la première dépense est en retard, plus aucune saisie tant qu'elle n'est pas justifiée.
    let rr = ent
        .cg_regie_a(c.etab, reg, CPE, r.id, t(16, 11))
        .await
        .unwrap();
    assert_eq!((rr.nb_en_retard, rr.nb_a_justifier), (1, 2));
    en_conflit(
        ent.cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(500, "Colle", 16),
            None,
            t(16, 11),
        )
        .await,
    );
    // Relances : une, puis aucune dans les 24 h ; le lendemain la seconde dépense, échue à son tour, est relancée aussi ; trois au plus chacune.
    assert_eq!(
        ent.cg_relancer_retards_regie_a(c.etab, c.sec, SEC, t(16, 11))
            .await
            .unwrap()
            .nb_relancees,
        1
    );
    assert_eq!(
        ent.cg_relancer_retards_regie_a(c.etab, c.sec, SEC, t(16, 20))
            .await
            .unwrap()
            .nb_relancees,
        0
    );
    assert_eq!(
        ent.cg_relancer_retards_regie_a(c.etab, c.sec, SEC, t(17, 12))
            .await
            .unwrap()
            .nb_relancees,
        2
    );
    assert_eq!(
        ent.cg_relancer_retards_regie_systeme(c.etab, t(18, 13))
            .await
            .unwrap()
            .nb_relancees,
        2
    );
    assert_eq!(
        ent.cg_relancer_retards_regie_systeme(c.etab, t(20, 13))
            .await
            .unwrap()
            .nb_relancees,
        1,
        "la première dépense a ses trois relances"
    );
    assert_eq!(
        ent.cg_relancer_retards_regie_systeme(c.etab, t(22, 13))
            .await
            .unwrap()
            .nb_relancees,
        0,
        "trois relances au plus"
    );
    let notifs: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'regie'")
        .bind(c.etab)
        .bind(reg)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(notifs, 6);
    // Un justificatif déposé en retard est signalé comme tel, puis la dépense se valide quand même.
    let d1 = ent
        .cg_deposer_justificatif_regie_a(c.etab, reg, CPE, d1.id, png(), t(17, 9))
        .await
        .unwrap();
    assert!(d1.en_retard && d1.etat == "a_valider");
    // Le comptable refuse l'autre dépense (jamais justifiée) avec un motif ; le régisseur est prévenu.
    invalide(
        ent.cg_refuser_depense_regie_a(c.etab, c.sec, SEC, d2.id, &motif("  "), t(17, 10))
            .await,
    );
    let d2 = ent
        .cg_refuser_depense_regie_a(c.etab, c.sec, SEC, d2.id, &motif("Aucun ticket"), t(17, 10))
        .await
        .unwrap();
    assert_eq!(d2.etat, "refusee");
    let rr = ent
        .cg_regie_a(c.etab, c.sec, SEC, r.id, t(17, 11))
        .await
        .unwrap();
    assert_eq!(
        (
            rr.refusees_centimes,
            rr.especes_attendues_centimes,
            rr.nb_en_retard
        ),
        (1_200, 40_000 - 2_500 - 1_200, 0)
    );
    // Clôture refusée tant qu'il reste une dépense à contrôler ou refusée.
    en_conflit(
        ent.cg_clore_regie_a(c.etab, c.sec, SEC, r.id, &motif("fin d'année"), t(17, 12))
            .await,
    );
    ent.cg_valider_depense_regie_a(
        c.etab,
        c.sec,
        SEC,
        d1.id,
        &ValiderDepenseBody {
            compte_charge_numero: "606400".into(),
        },
        t(17, 12),
    )
    .await
    .unwrap();
    en_conflit(
        ent.cg_clore_regie_a(c.etab, c.sec, SEC, r.id, &motif("fin d'année"), t(17, 13))
            .await,
    );
    // Le régisseur couvre la dépense refusée : régularisation sans écriture.
    en_conflit(
        ent.cg_regulariser_depense_regie_a(
            c.etab,
            c.sec,
            SEC,
            d1.id,
            &motif("déjà validée"),
            t(17, 13),
        )
        .await,
    );
    let d2 = ent
        .cg_regulariser_depense_regie_a(
            c.etab,
            c.sec,
            SEC,
            d2.id,
            &motif("remboursé en espèces le 17/12"),
            t(17, 14),
        )
        .await
        .unwrap();
    assert_eq!(d2.etat, "regularisee");
    assert_eq!(
        solde_compte(&ent, &c, "606400").await,
        (2_500, 0),
        "la dépense refusée n'est jamais comptabilisée"
    );
    // Clôture : l'avance restante (375 €) retourne à la banque, la régie ne bouge plus.
    let rc = ent
        .cg_clore_regie_a(c.etab, c.sec, SEC, r.id, &motif("fin d'année"), t(17, 15))
        .await
        .unwrap();
    assert_eq!(
        (rc.etat.as_str(), rc.solde_comptable_centimes),
        ("close", 0)
    );
    assert_eq!(solde_compte(&ent, &c, "543000").await, (40_000, 40_000));
    assert_eq!(solde_compte(&ent, &c, "512000").await, (37_500, 40_000));
    en_conflit(
        ent.cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(500, "Colle", 17),
            None,
            t(17, 16),
        )
        .await,
    );
    en_conflit(
        ent.cg_regie_reconstituer_a(c.etab, c.sec, SEC, r.id, &mouvement(100), t(17, 16))
            .await,
    );
    en_conflit(
        ent.cg_clore_regie_a(c.etab, c.sec, SEC, r.id, &motif("encore"), t(17, 17))
            .await,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn regie_plafonds_droits_et_gardes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, reg) = cadre(&ent, &cast).await;
    let r = creer(&ent, &c, reg, "VS", 20_000).await;
    // Un régisseur n'a qu'une régie active ; un code ne se réutilise pas.
    en_conflit(
        ent.cg_creer_regie_a(
            c.etab,
            c.sec,
            SEC,
            &CreerRegieBody {
                code: "AUTRE".into(),
                libelle: "Deuxième".into(),
                regisseur_user_id: reg,
                plafond_avance_centimes: 20_000,
                plafond_depense_centimes: None,
                delai_justificatif_heures: None,
            },
            t(14, 8),
        )
        .await,
    );
    invalide(
        ent.cg_creer_regie_a(
            c.etab,
            c.sec,
            SEC,
            &CreerRegieBody {
                code: "X".into(),
                libelle: "Plafonds incohérents".into(),
                regisseur_user_id: cast.compta.user_id,
                plafond_avance_centimes: 1_000,
                plafond_depense_centimes: Some(2_000),
                delai_justificatif_heures: None,
            },
            t(14, 8),
        )
        .await,
    );
    ent.cg_regie_consentir_avance_a(c.etab, c.sec, SEC, r.id, &mouvement(20_000), t(14, 9))
        .await
        .unwrap();
    // Plafond par dépense (150 €) et plafond des espèces attendues (200 € d'avance).
    en_conflit(
        ent.cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(15_001, "Imprimante", 14),
            None,
            t(14, 10),
        )
        .await,
    );
    invalide(
        ent.cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(0, "Rien", 14),
            None,
            t(14, 10),
        )
        .await,
    );
    invalide(
        ent.cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(500, "Futur", 15),
            None,
            t(14, 10),
        )
        .await,
    );
    let ancienne = SaisirDepenseBody {
        date_depense: chrono::NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(),
        ..depense(500, "Trop ancien", 14)
    };
    invalide(
        ent.cg_saisir_depense_a(c.etab, reg, CPE, r.id, &ancienne, None, t(14, 10))
            .await,
    );
    let grosse = ent
        .cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(15_000, "Lot de cahiers", 14),
            Some(png()),
            t(14, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        (grosse.etat.as_str(), grosse.a_justificatif),
        ("a_valider", true),
        "la photo prise sur place met la dépense à valider"
    );
    en_conflit(
        ent.cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(5_001, "Dépassement des espèces", 14),
            None,
            t(14, 11),
        )
        .await,
    );
    let petite = ent
        .cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(5_000, "Toner", 14),
            None,
            t(14, 11),
        )
        .await
        .unwrap();
    // Annulation : par son régisseur avec motif, jamais par une personne sans droit ; les espèces redeviennent disponibles.
    interdit(
        ent.cg_annuler_depense_regie_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            petite.id,
            &motif("erreur"),
            t(14, 12),
        )
        .await,
    );
    invalide(
        ent.cg_annuler_depense_regie_a(c.etab, reg, CPE, petite.id, &motif(""), t(14, 12))
            .await,
    );
    let p = ent
        .cg_annuler_depense_regie_a(
            c.etab,
            reg,
            CPE,
            petite.id,
            &motif("saisie en double"),
            t(14, 12),
        )
        .await
        .unwrap();
    assert_eq!(p.etat, "annulee");
    assert_eq!(
        ent.cg_regie_a(c.etab, reg, CPE, r.id, t(14, 12))
            .await
            .unwrap()
            .disponible_depense_centimes,
        5_000
    );
    // Séparation des tâches : le secrétariat, devenu régisseur d'une autre régie, ne valide pas sa propre dépense.
    donner(&ent, c.etab, c.sec, &["regie.depenser"]).await;
    donner(&ent, c.etab, cast.direction.user_id, &["regie.gerer"]).await;
    let r2 = ent
        .cg_creer_regie_a(
            c.etab,
            cast.direction.user_id,
            DIR,
            &CreerRegieBody {
                code: "SEC".into(),
                libelle: "Secrétariat".into(),
                regisseur_user_id: c.sec,
                plafond_avance_centimes: 10_000,
                plafond_depense_centimes: Some(5_000),
                delai_justificatif_heures: Some(24),
            },
            t(14, 8),
        )
        .await
        .unwrap();
    ent.cg_regie_consentir_avance_a(
        c.etab,
        cast.direction.user_id,
        DIR,
        r2.id,
        &mouvement(10_000),
        t(14, 9),
    )
    .await
    .unwrap();
    let ds = ent
        .cg_saisir_depense_a(
            c.etab,
            c.sec,
            SEC,
            r2.id,
            &depense(2_000, "Timbres", 14),
            Some(png()),
            t(14, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        ds.echeance_justificatif,
        t(15, 10),
        "délai de la régie : 24 h"
    );
    en_conflit(
        ent.cg_valider_depense_regie_a(
            c.etab,
            c.sec,
            SEC,
            ds.id,
            &ValiderDepenseBody {
                compte_charge_numero: "606400".into(),
            },
            t(14, 11),
        )
        .await,
    );
    interdit(
        ent.cg_refuser_depense_regie_a(c.etab, c.compta, COMPTA, ds.id, &motif("test"), t(14, 11))
            .await,
    );
    en_conflit(
        ent.cg_regulariser_depense_regie_a(c.etab, c.sec, SEC, ds.id, &motif("moi"), t(14, 11))
            .await,
    );
    // Passé le délai, le régisseur n'annule plus une dépense sans justificatif.
    let tard = ent
        .cg_saisir_depense_a(
            c.etab,
            reg,
            CPE,
            r.id,
            &depense(1_000, "Tardive", 14),
            None,
            t(14, 10),
        )
        .await
        .unwrap();
    en_conflit(
        ent.cg_annuler_depense_regie_a(c.etab, reg, CPE, tard.id, &motif("oubli"), t(17, 10))
            .await,
    );
    // Isolation : le régisseur ne voit que sa régie et ses dépenses ; une autre personne n'y accède pas.
    let vues = ent.cg_regies_a(c.etab, reg, CPE, t(14, 12)).await.unwrap();
    assert_eq!(
        vues.iter().map(|v| v.code.as_str()).collect::<Vec<_>>(),
        ["VS"]
    );
    assert_eq!(
        ent.cg_regies_a(c.etab, c.sec, SEC, t(14, 12))
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(ent
        .cg_depenses_regie_a(c.etab, reg, CPE, &FiltreDepensesRegie::default(), t(14, 12))
        .await
        .unwrap()
        .iter()
        .all(|d| d.regie_id == r.id));
    assert!(matches!(
        ent.cg_regie_a(c.etab, reg, CPE, r2.id, t(14, 12)).await,
        Err(EntDbError::Domain(_))
    ));
    interdit(
        ent.cg_regies_a(c.etab, cast.prof.user_id, "prof", t(14, 12))
            .await
            .map(|_| ()),
    );
    assert!(matches!(
        ent.cg_deposer_justificatif_regie_a(c.etab, reg, CPE, ds.id, png(), t(14, 12))
            .await,
        Err(EntDbError::Domain(_))
    ));
    // Garde-fous SQL : ni suppression, ni modification du montant, ni mouvement modifiable.
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("DELETE FROM ent_cg_regie_depense WHERE id = $1")
            .bind(grosse.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_cg_regie_depense SET montant_centimes = 1 WHERE id = $1")
            .bind(grosse.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_cg_regie_depense SET etat = 'validee' WHERE id = $1")
            .bind(grosse.id)
            .execute(pool)
            .await
            .is_err(),
        "validation sans écriture"
    );
    assert!(
        sqlx::query("UPDATE ent_cg_regie_mouvement SET montant_centimes = 1")
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_cg_regie WHERE id = $1")
        .bind(r.id)
        .execute(pool)
        .await
        .is_err());
}

/// Séparation des tâches : un gestionnaire ne se désigne pas régisseur, et celui qui tient la régie n'y fait aucun geste de gestion.
#[tokio::test]
async fn regie_le_gestionnaire_ne_manie_pas_sa_propre_regie() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, reg) = cadre(&ent, &cast).await;
    let corps = |code: &str, qui: Uuid| CreerRegieBody {
        code: code.into(),
        libelle: "Menus frais".into(),
        regisseur_user_id: qui,
        plafond_avance_centimes: 20_000,
        plafond_depense_centimes: None,
        delai_justificatif_heures: None,
    };
    donner(&ent, c.etab, c.sec, &["regie.depenser"]).await;
    invalide(
        ent.cg_creer_regie_a(c.etab, c.sec, SEC, &corps("MOI", c.sec), t(14, 8))
            .await,
    );
    let r = creer(&ent, &c, reg, "VS", 20_000).await;
    donner(&ent, c.etab, reg, &["regie.gerer"]).await;
    invalide(
        ent.cg_regie_consentir_avance_a(c.etab, reg, CPE, r.id, &mouvement(10_000), t(14, 9))
            .await,
    );
    invalide(
        ent.cg_regie_reconstituer_a(c.etab, reg, CPE, r.id, &mouvement(10_000), t(14, 9))
            .await,
    );
    invalide(
        ent.cg_regie_restituer_a(c.etab, reg, CPE, r.id, &mouvement(10_000), t(14, 9))
            .await,
    );
    invalide(
        ent.cg_clore_regie_a(c.etab, reg, CPE, r.id, &motif("fin"), t(14, 9))
            .await,
    );
}
