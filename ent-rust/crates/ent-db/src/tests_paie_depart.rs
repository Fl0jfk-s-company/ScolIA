//! Départs et temps (feature `labo`) : solde de tout compte, absence corrigée après la collecte, semaine d'heures supplémentaires à
//! cheval sur deux mois, jour férié dans un congé, annualisation.

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh12::*;
use crate::tests_paie_rh2::{cdd, droits_contrat, signature};
use chrono::NaiveDate;
use ent_types::paie_depart::*;
use ent_types::paie_rh::*;
use ent_types::paie_rh13e::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

/// Reprend les valeurs légales déposées « saisies » par les migrations en versions d'essai validées à compter de juillet. Les lignes
/// d'origine restent « saisies » : le référentiel est commun à tous les essais, et d'autres vérifient qu'elles ne sont pas validées
/// (et qu'avant juillet rien n'est calculable).
async fn valider_legales(ent: &PgEnt) {
    let lignes: Vec<(String, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT code, cle, idcc, valeur FROM ent_paie_parametre WHERE saisi_par = 'ScolIA - reprise des valeurs légales' \
          AND (code LIKE 'licenciement\\_%' OR code IN \
         ('cdd_taux_precarite', 'cp_precarite_dans_assiette', 'retraite_depart_mois', 'indemnite_rupture_exoneration_max', \
          'cp_taux_dixieme', 'cp_jours_droit_annuel', 'cp_diviseur_jour_ouvrable', 'majoration_hs', 'majoration_hc', \
          'plafond_hc_legal', 'annualisation_heures_annuelles', 'heures_temps_plein_mensuelles', 'contribution_rupture_taux'))",
    )
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    for (code, cle, idcc, valeur) in lignes {
        // Déjà reprise par un autre essai : la saisie est refusée, sans effet.
        let Ok(id) = ent
            .paie_parametre_saisir(
                &SaisirParametreBody {
                    code,
                    cle,
                    idcc,
                    valeur,
                    du: jour(7, 1),
                    au: None,
                    source_texte: "Valeur d'essai (départs)".into(),
                    source_url: None,
                },
                "Équipe paie A",
                t(9, 8),
            )
            .await
        else {
            continue;
        };
        let _ = ent
            .paie_parametre_valider(id, "Équipe paie B", t(9, 9))
            .await;
    }
}

async fn preparer(ent: &PgEnt, cast: &crate::seed::LaboCast) -> (Cadre, Uuid) {
    referentiel_national(ent).await;
    valider_legales(ent).await;
    let c = cadre(ent, cast).await;
    droits_contrat(ent, cast).await;
    donner(
        ent,
        c.etab,
        c.valid,
        &["rh.parametrer", "rh.temps.valider", "paie.arreter"],
    )
    .await;
    donner(
        ent,
        c.etab,
        c.gest,
        &[
            "paie.calculer",
            "paie.bulletins.lire",
            "paie.variables.gerer",
            "rh.temps.gerer",
        ],
    )
    .await;
    referentiel_employeur(ent, &c, EMP).await;
    let s = salarie(ent, &c, agent_de(ent, c.etab, cast.prof.user_id).await).await;
    (c, s.id)
}

async fn contrat_cdd(ent: &PgEnt, c: &Cadre, salarie: Uuid, du: NaiveDate, au: NaiveDate) -> Uuid {
    let k = ent
        .rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            salarie,
            &cdd("accroissement_temporaire", du, Some(au)),
            t(7, 9),
        )
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    ent.rh_fixer_remuneration_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &FixerRemunerationBody {
            du,
            salaire_base_mensuel_centimes: 250_000,
            taux_horaire_centimes: None,
        },
        t(7, 11),
    )
    .await
    .unwrap();
    ent.paie_profil_affecter_a(
        c.etab,
        c.gest,
        SEC,
        k.id,
        &profil("non_cadre", Some("a1"), du),
        t(7, 12),
    )
    .await
    .unwrap();
    k.id
}

async fn periode_arretee(ent: &PgEnt, c: &Cadre, m: u32) -> Uuid {
    let p = ent
        .rh_ouvrir_periode_a(
            c.etab,
            c.gest,
            SEC,
            &OuvrirPeriodeBody {
                employeur_id: c.employeur,
                mois: jour(m, 1),
            },
            t(7, 13),
        )
        .await
        .unwrap();
    arreter(ent, c, p.id).await;
    p.id
}

async fn arreter(ent: &PgEnt, c: &Cadre, periode: Uuid) {
    sqlx::query("UPDATE ent_rh_periode SET etat = 'arretee', arretee_le = now(), arretee_par_user_id = $2 WHERE id = $1")
        .bind(periode)
        .bind(c.valid)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

#[tokio::test]
async fn fin_de_cdd_exige_le_solde_et_le_paie() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, s) = preparer(&ent, &cast).await;
    let k = contrat_cdd(&ent, &c, s, jour(10, 1), jour(10, 31)).await;
    let p = periode_arretee(&ent, &c, 10).await;
    let texte = ent
        .paie_apercu_periode_a(c.etab, c.gest, SEC, p)
        .await
        .unwrap()
        .blocages
        .join(" | ");
    assert!(texte.contains("solde de tout compte"), "{texte}");
    let corps = EtablirSoldeBody {
        cp_jours_en_cours_milli: 2_500,
        cp_jours_acquis_en_cours_milli: 2_500,
        ..Default::default()
    };
    interdit(
        ent.paie_solde_etablir_a(c.etab, c.valid, COMPTA, k, &corps, t(7, 13))
            .await,
    );
    let solde = ent
        .paie_solde_etablir_a(c.etab, c.gest, SEC, k, &corps, t(7, 13))
        .await
        .unwrap();
    assert!(solde.precarite_due);
    let calcul = ent
        .paie_calculer_periode_a(c.etab, c.gest, SEC, p, t(7, 14))
        .await
        .unwrap();
    // 2 500 € + précarité 250 € + congés : 10 % de 2 750 € = 275 € (le maintien, 2,5/26 de 2 500 € = 240,38 €, est moindre).
    assert_eq!(calcul.bulletins[0].brut_centimes, 250_000 + 25_000 + 27_500);
}

/// Employeur en jours ouvrés : les jours saisis comme au compteur sont convertis avant d'être payés (5 ouvrés = 6 ouvrables).
#[tokio::test]
async fn solde_en_jours_ouvres_paye_l_equivalent_ouvrable() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, s) = preparer(&ent, &cast).await;
    let k = contrat_cdd(&ent, &c, s, jour(10, 1), jour(10, 31)).await;
    let p = periode_arretee(&ent, &c, 10).await;
    sqlx::query("UPDATE ent_rh_employeur SET conges_mode = 'ouvres' WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let corps = EtablirSoldeBody {
        cp_jours_en_cours_milli: 5_000,
        cp_jours_acquis_en_cours_milli: 5_000,
        ..Default::default()
    };
    ent.paie_solde_etablir_a(c.etab, c.gest, SEC, k, &corps, t(7, 13))
        .await
        .unwrap();
    let calcul = ent
        .paie_calculer_periode_a(c.etab, c.gest, SEC, p, t(7, 14))
        .await
        .unwrap();
    // 2 500 € + précarité 250 € + maintien de 6 jours ouvrables sur 26 : 576,92 € (plus que le dixième).
    assert_eq!(calcul.bulletins[0].brut_centimes, 250_000 + 25_000 + 57_692);
}

#[tokio::test]
async fn semaine_a_cheval_et_absence_corrigee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, s) = preparer(&ent, &cast).await;
    // Un élément d'absence collecté puis raccourci, puis supprimé.
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let absence = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, cause, etat, debut, fin, saisie_par_user_id, saisie_canal) \
         VALUES ($1, $2, $3, 'rh', 'validee', '2026-10-05T08:00:00Z', '2026-10-07T17:00:00Z', $4, 'agent')",
    )
    .bind(absence)
    .bind(c.etab)
    .bind(agent)
    .bind(cast.prof.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let element = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_absp_element_paie (id, etablissement_id, agent_id, absence_id, mois, nature_code, quantite, unite) \
         VALUES ($1, $2, $3, $4, '2026-10-01', 'sans_solde', 3, 'jour')",
    )
    .bind(element)
    .bind(c.etab)
    .bind(agent)
    .bind(absence)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let p = ent
        .rh_ouvrir_periode_a(
            c.etab,
            c.gest,
            SEC,
            &OuvrirPeriodeBody {
                employeur_id: c.employeur,
                mois: jour(10, 1),
            },
            t(7, 13),
        )
        .await
        .unwrap();
    ent.rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 13))
        .await
        .unwrap();
    sqlx::query("UPDATE ent_absp_element_paie SET quantite = 1 WHERE id = $1")
        .bind(element)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r = ent
        .rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 14))
        .await
        .unwrap();
    assert_eq!((r.creees, r.annulees), (1, 1));
    sqlx::query("UPDATE ent_absp_absence SET etat = 'annulee' WHERE id = $1")
        .bind(absence)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r = ent
        .rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 15))
        .await
        .unwrap();
    assert_eq!((r.creees, r.annulees), (0, 1));

    // Semaine du 28 septembre : 8 h payées en septembre, 2 h le 1er octobre → seconde tranche.
    contrat_cdd(&ent, &c, s, jour(9, 1), jour(12, 31)).await;
    let mut periodes = vec![];
    for (m, le, centi) in [(9, jour(9, 29), 800), (10, jour(10, 1), 200)] {
        let h = ent
            .rh_demander_heure_a(
                c.etab,
                c.gest,
                SEC,
                s,
                &DemanderHeureBody {
                    le,
                    nature: "supplementaire".into(),
                    duree_centi: centi,
                    attestee: false,
                },
                t(7, 16),
            )
            .await
            .unwrap();
        ent.rh_decider_heure_a(
            c.etab,
            c.valid,
            COMPTA,
            h.id,
            &DecisionBody {
                accepter: true,
                motif: None,
            },
            t(7, 16),
        )
        .await
        .unwrap();
        let periode = if m == 10 {
            p.id
        } else {
            ent.rh_ouvrir_periode_a(
                c.etab,
                c.gest,
                SEC,
                &OuvrirPeriodeBody {
                    employeur_id: c.employeur,
                    mois: jour(m, 1),
                },
                t(7, 16),
            )
            .await
            .unwrap()
            .id
        };
        ent.rh_importer_variables_a(c.etab, c.gest, SEC, periode, t(7, 17))
            .await
            .unwrap();
        ent.rh_valider_variables_a(c.etab, c.gest, SEC, periode, t(7, 17))
            .await
            .unwrap();
        arreter(&ent, &c, periode).await;
        periodes.push(periode);
    }
    let calcul = ent
        .paie_calculer_periode_a(c.etab, c.gest, SEC, periodes[1], t(7, 18))
        .await
        .unwrap();
    // 2 h à 50 % sur 151,67 h : 2 500 € × 2 / 151,67 × 1,5 ≈ 49,45 € (à 25 % : 41,21 €).
    let supplement = calcul.bulletins[0].brut_centimes - 250_000;
    assert!((4_940..=4_950).contains(&supplement), "{supplement}");
}

#[tokio::test]
async fn jour_ferie_dans_un_conge_et_annualisation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, s) = preparer(&ent, &cast).await;
    contrat_cdd(&ent, &c, s, jour(9, 1), jour(11, 30)).await;
    let declare = ent
        .rh_declarer_compteur_a(
            c.etab,
            c.gest,
            SEC,
            &DeclarerCompteurBody {
                code: "cp".into(),
                libelle: "Congés".into(),
                unite: "jours".into(),
            },
            t(7, 9),
        )
        .await;
    assert!(declare.is_ok() || matches!(declare, Err(EntDbError::Refus(..))));
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let absence = Uuid::new_v4();
    // Du lundi 9 au vendredi 13 novembre : le 11 est férié. En jours ouvrables jusqu'à la reprise : cinq (samedi compris).
    sqlx::query(
        "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, cause, etat, debut, fin, saisie_par_user_id, saisie_canal) \
         VALUES ($1, $2, $3, 'rh', 'validee', '2026-11-09T07:00:00Z', '2026-11-13T17:00:00Z', $4, 'agent')",
    )
    .bind(absence)
    .bind(c.etab)
    .bind(agent)
    .bind(cast.prof.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let solde = ent
        .rh_decompter_conge_a(c.etab, c.gest, SEC, s, "cp", absence, t(7, 11))
        .await
        .unwrap();
    assert_eq!(solde.solde_milli, -5_000);

    // Annualisation terminée par la sortie : 10 h déjà payées au fil des mois ne se repaient pas.
    let a = ent
        .paie_annualisation_declarer_a(
            c.etab,
            c.gest,
            SEC,
            s,
            &DeclarerAnnualisationBody {
                du: jour(9, 1),
                au: NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
            },
            t(7, 9),
        )
        .await
        .unwrap();
    let h = ent
        .rh_demander_heure_a(
            c.etab,
            c.gest,
            SEC,
            s,
            &DemanderHeureBody {
                le: jour(10, 6),
                nature: "supplementaire".into(),
                duree_centi: 1_000,
                attestee: false,
            },
            t(7, 9),
        )
        .await
        .unwrap();
    ent.rh_decider_heure_a(
        c.etab,
        c.valid,
        COMPTA,
        h.id,
        &DecisionBody {
            accepter: true,
            motif: None,
        },
        t(7, 9),
    )
    .await
    .unwrap();
    let p = ent
        .rh_ouvrir_periode_a(
            c.etab,
            c.gest,
            SEC,
            &OuvrirPeriodeBody {
                employeur_id: c.employeur,
                mois: jour(10, 1),
            },
            t(7, 13),
        )
        .await
        .unwrap();
    ent.rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 13))
        .await
        .unwrap();
    ent.rh_valider_variables_a(c.etab, c.gest, SEC, p.id, t(7, 13))
        .await
        .unwrap();
    arreter(&ent, &c, p.id).await;
    let apres_sortie = chrono::DateTime::parse_from_rfc3339("2026-12-07T10:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let dues = |heures: i64| CalculerRegularisationBody {
        heures_effectuees_centiemes: heures,
    };
    let zero = ent
        .paie_regularisation_a(c.etab, c.gest, SEC, a.id, &dues(0), apres_sortie)
        .await
        .unwrap();
    let r = ent
        .paie_regularisation_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            &dues(zero.heures_dues_centiemes + 1_500),
            apres_sortie,
        )
        .await
        .unwrap();
    assert_eq!((r.sens.as_str(), r.ecart_centiemes), ("a_payer", 500));
}
