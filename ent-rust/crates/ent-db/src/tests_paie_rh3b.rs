//! Socle 49 (paie), lot RH3b : acquisition paramétrée, décompte des congés, heures, régularisation (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | règle sourcée, sans chevauchement ; acquisition mensuelle au prorata, rejouable sans effet ; mois futur refusé | `regle_et_acquisition_idempotente` |
//! | congé validé décompté une fois, recrédité une fois s'il est annulé ; absence non validée refusée | `conges_decomptes_une_fois` |
//! | heures : doublon, soi-même interdit, refus motivé, annulation, contenu immuable en base | `heures_demande_et_decision` |
//! | régularisation : période terminée, une seule proposition, décision motivée par la validation | `regularisation_fin_de_periode` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdi, droits_contrat, signature};
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

async fn preparer(ent: &PgEnt, c: &Cadre) {
    donner(ent, c.etab, c.gest, &["rh.temps.gerer"]).await;
    donner(ent, c.etab, c.valid, &["rh.temps.valider"]).await;
    for (code, unite) in [("cp", "jours"), ("heures_annualisees", "heures")] {
        let r = ent
            .rh_declarer_compteur_a(
                c.etab,
                c.gest,
                SEC,
                &DeclarerCompteurBody {
                    code: code.into(),
                    libelle: format!("Compteur {code}"),
                    unite: unite.into(),
                },
                t(7, 9),
            )
            .await;
        match r {
            Ok(_) | Err(EntDbError::Refus(_, _)) => {}
            Err(e) => panic!("déclaration : {e:?}"),
        }
    }
}

fn regle() -> DefinirRegleAcquisitionBody {
    DefinirRegleAcquisitionBody {
        du: jour(1, 1),
        au: None,
        quantite_mensuelle_milli: 2_500,
        plafond_milli: Some(30_000),
        assimile_absences: true,
        source_texte: "Paramètre de test (valeur [NV], à valider par le juriste)".into(),
    }
}

fn solde(l: &[SoldeDto], code: &str) -> i64 {
    l.iter().find(|s| s.code == code).unwrap().solde_milli
}

#[tokio::test]
async fn regle_et_acquisition_idempotente() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    droits_contrat(&ent, &cast).await;
    // Sans le droit : refus ; source obligatoire ; bornes.
    interdit(
        ent.rh_definir_regle_acquisition_a(c.etab, c.valid, COMPTA, "cp", &regle(), t(7, 9))
            .await,
    );
    invalide(
        ent.rh_definir_regle_acquisition_a(
            c.etab,
            c.gest,
            SEC,
            "cp",
            &DefinirRegleAcquisitionBody {
                source_texte: "  ".into(),
                ..regle()
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_definir_regle_acquisition_a(
            c.etab,
            c.gest,
            SEC,
            "cp",
            &DefinirRegleAcquisitionBody {
                plafond_milli: Some(1_000),
                ..regle()
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_definir_regle_acquisition_a(c.etab, c.gest, SEC, "cet", &regle(), t(7, 9))
            .await,
    );
    match ent
        .rh_definir_regle_acquisition_a(c.etab, c.gest, SEC, "cp", &regle(), t(7, 9))
        .await
    {
        Ok(r) => assert_eq!(r.quantite_mensuelle_milli, 2_500),
        Err(EntDbError::Refus(_, _)) => {} // règle déjà posée par un rejeu dans la même base
        Err(e) => panic!("{e:?}"),
    }
    en_conflit(
        ent.rh_definir_regle_acquisition_a(c.etab, c.gest, SEC, "cp", &regle(), t(7, 9))
            .await,
    );
    assert!(!ent
        .rh_regles_acquisition_a(c.etab, c.gest, SEC)
        .await
        .unwrap()
        .is_empty());
    // Deux salariés : un contrat depuis le 1er septembre, un depuis le 16 octobre (prorata 16/31).
    let (s1, _) = sous_contrat_cast(&ent, &cast, &c, cast.prof.user_id, jour(9, 1)).await;
    let (s2, _) = sous_contrat_cast(&ent, &cast, &c, cast.cpe.user_id, jour(10, 16)).await;
    interdit(
        ent.rh_acquerir_mois_a(c.etab, c.valid, COMPTA, jour(9, 1), t(7, 11))
            .await,
    );
    invalide(
        ent.rh_acquerir_mois_a(
            c.etab,
            c.gest,
            SEC,
            jour(1, 1) + chrono::Months::new(12),
            t(7, 11),
        )
        .await,
    );
    ent.rh_acquerir_mois_a(c.etab, c.gest, SEC, jour(9, 15), t(7, 11))
        .await
        .unwrap();
    let r = ent
        .rh_acquerir_mois_a(c.etab, c.gest, SEC, jour(10, 3), t(7, 12))
        .await
        .unwrap();
    assert!(r.creees >= 1);
    assert_eq!(
        solde(
            &ent.rh_soldes_a(c.etab, c.gest, SEC, s1.id).await.unwrap(),
            "cp"
        ),
        5_000
    );
    assert_eq!(
        solde(
            &ent.rh_soldes_a(c.etab, c.gest, SEC, s2.id).await.unwrap(),
            "cp"
        ),
        1_290
    );
    // Rejeu : aucun mouvement de plus.
    let r = ent
        .rh_acquerir_mois_a(c.etab, c.gest, SEC, jour(10, 1), t(7, 13))
        .await
        .unwrap();
    assert_eq!(r.creees, 0);
    assert!(r.deja_faites >= 2);
    assert_eq!(
        solde(
            &ent.rh_soldes_a(c.etab, c.gest, SEC, s1.id).await.unwrap(),
            "cp"
        ),
        5_000
    );
    // Un mois avant le contrat : rien pour le second salarié.
    ent.rh_acquerir_mois_a(c.etab, c.gest, SEC, jour(9, 1), t(7, 14))
        .await
        .unwrap();
    assert_eq!(
        solde(
            &ent.rh_soldes_a(c.etab, c.gest, SEC, s2.id).await.unwrap(),
            "cp"
        ),
        1_290
    );
}

async fn sous_contrat_cast(
    ent: &PgEnt,
    cast: &crate::seed::LaboCast,
    c: &Cadre,
    user: Uuid,
    du: NaiveDate,
) -> (SalarieDto, ContratDto) {
    droits_contrat(ent, cast).await;
    let agent = agent_de(ent, c.etab, user).await;
    let s = salarie(ent, c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(du), t(7, 9))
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
    (s, k)
}

async fn absence(ent: &PgEnt, c: &Cadre, user: Uuid, etat: &str, debut: &str, fin: &str) -> Uuid {
    let agent = agent_de(ent, c.etab, user).await;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, cause, etat, debut, fin, saisie_par_user_id, saisie_canal) \
         VALUES ($1, $2, $3, 'rh', $4, $5::timestamptz, $6::timestamptz, $7, 'agent')",
    )
    .bind(id)
    .bind(c.etab)
    .bind(agent)
    .bind(etat)
    .bind(debut)
    .bind(fin)
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn conges_decomptes_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let (s, _) = sous_contrat_cast(&ent, &cast, &c, cast.prof.user_id, jour(9, 1)).await;
    ent.rh_mouvement_compteur_a(
        c.etab,
        c.gest,
        SEC,
        s.id,
        "cp",
        &MouvementCompteurBody {
            origine: "reprise".into(),
            date: jour(9, 1),
            quantite_milli: 5_000,
            motif: None,
        },
        t(7, 10),
    )
    .await
    .unwrap();
    // Lundi 14 au mercredi 16 décembre : trois jours ouvrés.
    let a = absence(
        &ent,
        &c,
        cast.prof.user_id,
        "validee",
        "2026-12-14T00:00:00+01:00",
        "2026-12-17T00:00:00+01:00",
    )
    .await;
    interdit(
        ent.rh_decompter_conge_a(c.etab, c.valid, COMPTA, s.id, "cp", a, t(7, 11))
            .await,
    );
    let r = ent
        .rh_decompter_conge_a(c.etab, c.gest, SEC, s.id, "cp", a, t(7, 11))
        .await
        .unwrap();
    assert_eq!(r.solde_milli, 2_000);
    en_conflit(
        ent.rh_decompter_conge_a(c.etab, c.gest, SEC, s.id, "cp", a, t(7, 12))
            .await,
    );
    // Vendredi 18 à Paris (soit du 17 à 23 h au 18 à 23 h UTC) : un seul jour, pas le jeudi.
    let nuit = absence(
        &ent,
        &c,
        cast.prof.user_id,
        "validee",
        "2026-12-17T23:00:00Z",
        "2026-12-18T23:00:00Z",
    )
    .await;
    let r = ent
        .rh_decompter_conge_a(c.etab, c.gest, SEC, s.id, "cp", nuit, t(7, 12))
        .await
        .unwrap();
    assert_eq!(r.solde_milli, 1_000);
    // Absence non validée : refusée ; absence d'un autre : introuvable.
    let b = absence(
        &ent,
        &c,
        cast.prof.user_id,
        "declaree",
        "2026-12-21T00:00:00+01:00",
        "2026-12-22T00:00:00+01:00",
    )
    .await;
    en_conflit(
        ent.rh_decompter_conge_a(c.etab, c.gest, SEC, s.id, "cp", b, t(7, 12))
            .await,
    );
    assert!(ent
        .rh_decompter_conge_a(c.etab, c.gest, SEC, s.id, "cp", Uuid::new_v4(), t(7, 12))
        .await
        .is_err());
    // Recrédit : seulement si l'absence est annulée, une seule fois.
    en_conflit(
        ent.rh_recrediter_conge_a(c.etab, c.gest, SEC, s.id, "cp", a, t(7, 13))
            .await,
    );
    sqlx::query(
        "UPDATE ent_absp_absence SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(a)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let r = ent
        .rh_recrediter_conge_a(c.etab, c.gest, SEC, s.id, "cp", a, t(7, 13))
        .await
        .unwrap();
    assert_eq!(r.solde_milli, 4_000);
    en_conflit(
        ent.rh_recrediter_conge_a(c.etab, c.gest, SEC, s.id, "cp", a, t(7, 14))
            .await,
    );
}

#[tokio::test]
async fn heures_demande_et_decision() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let corps = DemanderHeureBody {
        le: jour(12, 1),
        nature: "supplementaire".into(),
        duree_centi: 150,
        attestee: false,
    };
    interdit(
        ent.rh_demander_heure_a(c.etab, c.valid, COMPTA, s.id, &corps, t(7, 9))
            .await,
    );
    for mauvais in [
        DemanderHeureBody {
            nature: "nuit".into(),
            ..corps.clone()
        },
        DemanderHeureBody {
            duree_centi: 0,
            ..corps.clone()
        },
        DemanderHeureBody {
            duree_centi: 2_401,
            ..corps.clone()
        },
        DemanderHeureBody {
            le: jour(12, 7) + chrono::Duration::days(40),
            ..corps.clone()
        },
    ] {
        invalide(
            ent.rh_demander_heure_a(c.etab, c.gest, SEC, s.id, &mauvais, t(7, 9))
                .await,
        );
    }
    let h = ent
        .rh_demander_heure_a(c.etab, c.gest, SEC, s.id, &corps, t(7, 9))
        .await
        .unwrap();
    assert_eq!(h.etat, "demandee");
    en_conflit(
        ent.rh_demander_heure_a(c.etab, c.gest, SEC, s.id, &corps, t(7, 9))
            .await,
    );
    // Le salarié ne saisit pas ses propres heures, même avec le droit de gestion.
    donner(
        &ent,
        c.etab,
        cast.prof.user_id,
        &["rh.temps.gerer", "rh.temps.valider"],
    )
    .await;
    interdit(
        ent.rh_demander_heure_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            s.id,
            &corps,
            t(7, 9),
        )
        .await,
    );
    // Validation : droit distinct, jamais pour soi-même ; refus motivé.
    let oui = DecisionBody {
        accepter: true,
        motif: None,
    };
    interdit(
        ent.rh_decider_heure_a(c.etab, c.gest, SEC, h.id, &oui, t(7, 10))
            .await,
    );
    interdit(
        ent.rh_decider_heure_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            h.id,
            &oui,
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.rh_decider_heure_a(
            c.etab,
            c.valid,
            COMPTA,
            h.id,
            &DecisionBody {
                accepter: false,
                motif: None,
            },
            t(7, 10),
        )
        .await,
    );
    let v = ent
        .rh_decider_heure_a(c.etab, c.valid, COMPTA, h.id, &oui, t(7, 10))
        .await
        .unwrap();
    assert_eq!(v.etat, "validee");
    en_conflit(
        ent.rh_decider_heure_a(c.etab, c.valid, COMPTA, h.id, &oui, t(7, 11))
            .await,
    );
    // Le contenu d'une demande est immuable en base.
    let r = sqlx::query(
        "UPDATE ent_rh_heure SET duree_centi = 300 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(h.id)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err(), "durée modifiée");
    let r = sqlx::query("DELETE FROM ent_rh_heure WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(h.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "heure supprimée");
    // Lecture du mois ; annulation d'une validée, une seule fois ; l'heure peut alors être redemandée.
    let l = ent
        .rh_heures_a(c.etab, c.gest, SEC, s.id, jour(12, 20))
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    let a = ent
        .rh_annuler_heure_a(c.etab, c.gest, SEC, h.id, t(7, 12))
        .await
        .unwrap();
    assert_eq!(a.etat, "annulee");
    en_conflit(
        ent.rh_annuler_heure_a(c.etab, c.gest, SEC, h.id, t(7, 13))
            .await,
    );
    let h2 = ent
        .rh_demander_heure_a(c.etab, c.gest, SEC, s.id, &corps, t(7, 14))
        .await
        .unwrap();
    let ref_ = ent
        .rh_decider_heure_a(
            c.etab,
            c.valid,
            COMPTA,
            h2.id,
            &DecisionBody {
                accepter: false,
                motif: Some("heure non effectuée".into()),
            },
            t(7, 15),
        )
        .await
        .unwrap();
    assert_eq!(ref_.etat, "refusee");
}

#[tokio::test]
async fn regularisation_fin_de_periode() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let (s, k) = sous_contrat_cast(&ent, &cast, &c, cast.prof.user_id, jour(9, 1)).await;
    let regime = ent
        .rh_definir_regime_temps_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &DefinirRegimeBody {
                du: jour(9, 1),
                annualise: true,
                heures_annuelles_milli: Some(1_607_000),
            },
            t(7, 9),
        )
        .await
        .unwrap();
    // Période non terminée : conflit.
    en_conflit(
        ent.rh_proposer_regularisation_a(c.etab, c.gest, SEC, regime.id, t(7, 10))
            .await,
    );
    ent.rh_mouvement_compteur_a(
        c.etab,
        c.gest,
        SEC,
        s.id,
        "heures_annualisees",
        &MouvementCompteurBody {
            origine: "acquisition".into(),
            date: jour(9, 15),
            quantite_milli: 130_000,
            motif: None,
        },
        t(7, 10),
    )
    .await
    .unwrap();
    // Un nouveau régime clôt le premier la veille.
    ent.rh_definir_regime_temps_a(
        c.etab,
        c.gest,
        SEC,
        k.id,
        &DefinirRegimeBody {
            du: jour(10, 1),
            annualise: false,
            heures_annuelles_milli: None,
        },
        t(7, 11),
    )
    .await
    .unwrap();
    interdit(
        ent.rh_proposer_regularisation_a(c.etab, c.valid, COMPTA, regime.id, t(7, 12))
            .await,
    );
    let p = ent
        .rh_proposer_regularisation_a(c.etab, c.gest, SEC, regime.id, t(7, 12))
        .await
        .unwrap();
    assert_eq!(p.heures_faites_milli, 130_000);
    // 1 607 h × 30 / 365.
    assert_eq!(p.heures_annuelles_milli, 132_082);
    assert_eq!(p.ecart_milli, 2_082);
    assert_eq!(p.etat, "proposee");
    en_conflit(
        ent.rh_proposer_regularisation_a(c.etab, c.gest, SEC, regime.id, t(7, 13))
            .await,
    );
    // Jamais appliquée seule : décision motivée, par la validation.
    let oui = DecisionBody {
        accepter: true,
        motif: Some("heures à rattraper au prochain exercice".into()),
    };
    interdit(
        ent.rh_decider_regularisation_a(c.etab, c.gest, SEC, p.id, &oui, t(7, 14))
            .await,
    );
    invalide(
        ent.rh_decider_regularisation_a(
            c.etab,
            c.valid,
            COMPTA,
            p.id,
            &DecisionBody {
                accepter: true,
                motif: None,
            },
            t(7, 14),
        )
        .await,
    );
    let d = ent
        .rh_decider_regularisation_a(c.etab, c.valid, COMPTA, p.id, &oui, t(7, 14))
        .await
        .unwrap();
    assert_eq!(d.etat, "appliquee");
    en_conflit(
        ent.rh_decider_regularisation_a(c.etab, c.valid, COMPTA, p.id, &oui, t(7, 15))
            .await,
    );
    let l = ent
        .rh_regularisations_a(c.etab, c.gest, SEC, s.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    // La proposition est immuable en base.
    let r = sqlx::query("UPDATE ent_rh_regularisation_periode SET ecart_milli = 0 WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(p.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn reglages_par_defaut_et_passage_automatique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &c).await;
    let (s, _) = sous_contrat_cast(&ent, &cast, &c, cast.prof.user_id, jour(9, 1)).await;
    interdit(
        ent.rh_installer_reglages_conges_a(c.etab, c.valid, COMPTA, Some(jour(9, 1)), t(7, 11))
            .await,
    );
    let regles = ent
        .rh_installer_reglages_conges_a(c.etab, c.gest, SEC, Some(jour(9, 1)), t(7, 11))
        .await
        .unwrap();
    assert!(regles.iter().any(|r| r.code == "cp"));
    ent.rh_passer_compteurs_a(c.etab, c.gest, SEC, t(7, 12))
        .await
        .unwrap();
    let apres = solde(&ent.rh_soldes_a(c.etab, c.gest, SEC, s.id).await.unwrap(), "cp");
    assert!(apres > 0, "les mois échus sont acquis : {apres}");
    let rejeu = ent
        .rh_passer_compteurs_a(c.etab, c.gest, SEC, t(7, 13))
        .await
        .unwrap();
    assert_eq!(rejeu.acquisitions, 0);
}
