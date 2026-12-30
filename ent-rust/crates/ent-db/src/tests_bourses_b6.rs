//! Socle 26, lots B6, B7, B7b, B9 : aides locales, quotient, primes, recours, pilotage. Base locale de test (feature `labo`).

use super::*;
use crate::bourses_b0::{AccorderDossier, CreerCampagne, MotiverDossier, OuvrirDossier};
use crate::bourses_b6::*;
use crate::tests_evaluations::labo;
use chrono::Duration;
use uuid::Uuid;

fn annee_libre() -> String {
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000; // année valide : 1990..=2200 (annee_scolaire_valide)
    format!("{n}-{}", n + 1)
}

#[tokio::test]
async fn aides_locales_et_quotient_tiennent_leurs_plafonds_et_leur_historique() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let annee = annee_libre();
    let creer = |libelle: &str, plafond, budget| CreerDispositif {
        annee_scolaire: annee.clone(),
        libelle: libelle.into(),
        financeur: "region".into(),
        cible: "voyage".into(),
        plafond_eleve_centimes: plafond,
        budget_centimes: budget,
    };

    assert!(matches!(
        ent.bourses_dispositif_creer_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            creer("X", 100, None)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let mut mauvais = creer("Y", 100, None);
    mauvais.financeur = "mairie_de_mars".into();
    assert!(matches!(
        ent.bourses_dispositif_creer_for_actor(etab, compta, "compta", mauvais)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    // Un budget inférieur au plafond par élève n'a pas de sens.
    assert!(matches!(
        ent.bourses_dispositif_creer_for_actor(
            etab,
            compta,
            "compta",
            creer("Z", 5_000, Some(100))
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let d = ent
        .bourses_dispositif_creer_for_actor(
            etab,
            compta,
            "compta",
            creer("Voyage région", 30_000, Some(50_000)),
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.bourses_dispositif_creer_for_actor(
            etab,
            compta,
            "compta",
            creer("Voyage région", 1, None)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));

    let attribuer = |eleve, m| AttribuerAide {
        dispositif_id: d.id,
        eleve_id: eleve,
        montant_centimes: m,
    };
    assert!(matches!(
        ent.bourses_aide_attribuer_for_actor(
            etab,
            compta,
            "compta",
            attribuer(cast.eleve_lea_id, 30_001)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let a1 = ent
        .bourses_aide_attribuer_for_actor(
            etab,
            compta,
            "compta",
            attribuer(cast.eleve_lea_id, 30_000),
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.bourses_aide_attribuer_for_actor(
            etab,
            compta,
            "compta",
            attribuer(cast.eleve_lea_id, 100)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Budget : 20 000 restent ; 20 001 refusé, 20 000 accepté ; la base refuse aussi sans le service.
    assert!(matches!(
        ent.bourses_aide_attribuer_for_actor(
            etab,
            compta,
            "compta",
            attribuer(cast.eleve_tom_id, 20_001)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(sqlx::query("INSERT INTO brs_aide_attribution (id, etablissement_id, dispositif_id, eleve_id, montant_centimes, decide_par) VALUES ($1, $2, $3, $4, 20001, $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(d.id).bind(cast.eleve_tom_id).bind(compta).execute(ent.pool_verif()).await.is_err());
    ent.bourses_aide_attribuer_for_actor(
        etab,
        compta,
        "compta",
        attribuer(cast.eleve_tom_id, 20_000),
    )
    .await
    .unwrap();
    // Famille : rien tant que le règlement n'est pas publié ; ensuite, seulement ses propres enfants.
    assert!(ent
        .bourses_mes_aides_for_actor(etab, cast.parent_lea.user_id, "parent")
        .await
        .unwrap()
        .aides_locales
        .is_empty());
    let d = ent
        .bourses_dispositif_publier_for_actor(etab, compta, "compta", d.id)
        .await
        .unwrap();
    assert!(d.publie && d.reste_centimes == Some(0));
    assert!(matches!(
        ent.bourses_dispositif_publier_for_actor(etab, compta, "compta", d.id)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let lea = ent
        .bourses_mes_aides_for_actor(etab, cast.parent_lea.user_id, "parent")
        .await
        .unwrap();
    let mes: Vec<_> = lea
        .aides_locales
        .iter()
        .filter(|a| a.annee_scolaire == annee)
        .collect();
    assert_eq!(mes.len(), 1);
    assert_eq!(
        (mes[0].montant_centimes, mes[0].financeur_libelle.as_str()),
        (30_000, "Région")
    );
    assert!(matches!(
        ent.bourses_mes_aides_for_actor(etab, compta, "compta")
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Annulation motivée, définitive, jamais de suppression.
    assert!(matches!(
        ent.bourses_aide_annuler_for_actor(
            etab,
            compta,
            "compta",
            a1.id,
            MotiverAnnulation {
                motif_code: "au feeling".into()
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let a1 = ent
        .bourses_aide_annuler_for_actor(
            etab,
            compta,
            "compta",
            a1.id,
            MotiverAnnulation {
                motif_code: "doublon".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(a1.statut, "annulee");
    assert!(matches!(
        ent.bourses_aide_annuler_for_actor(
            etab,
            compta,
            "compta",
            a1.id,
            MotiverAnnulation {
                motif_code: "doublon".into()
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(
        sqlx::query("DELETE FROM brs_aide_attribution WHERE id = $1")
            .bind(a1.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Quotient : une version par saisie, la dernière fait foi ; les anciennes restent.
    let q = |v| PoserQuotient {
        eleve_id: cast.eleve_lea_id,
        annee_scolaire: annee.clone(),
        quotient_euros: v,
        document_id: None,
    };
    assert!(matches!(
        ent.bourses_quotient_poser_for_actor(etab, compta, "compta", q(20_001))
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        ent.bourses_quotient_poser_for_actor(etab, cast.parent_lea.user_id, "parent", q(800))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(
        ent.bourses_quotient_poser_for_actor(etab, compta, "compta", q(800))
            .await
            .unwrap()
            .version,
        1
    );
    let v2 = ent
        .bourses_quotient_poser_for_actor(etab, compta, "compta", q(650))
        .await
        .unwrap();
    assert_eq!((v2.version, v2.quotient_euros), (2, 650));
    assert_eq!(
        ent.bourses_quotients_for_actor(etab, compta, "compta", cast.eleve_lea_id, &annee)
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(
        sqlx::query("UPDATE brs_quotient SET quotient_euros = 1 WHERE eleve_id = $1")
            .bind(cast.eleve_lea_id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn primes_recours_et_pilotage_suivent_le_dossier() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let annee = annee_libre();
    let camp = ent
        .bourses_campagne_creer_for_actor(
            etab,
            compta,
            "compta",
            CreerCampagne {
                annee_scolaire: annee.clone(),
                libelle: "B7".into(),
                ouverture: jour,
                cloture_prevue: jour + Duration::days(30),
            },
        )
        .await
        .unwrap();
    let d1 = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: cast.eleve_lea_id,
                reference_externe: None,
            },
        )
        .await
        .unwrap();
    let d2 = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: cast.eleve_tom_id,
                reference_externe: None,
            },
        )
        .await
        .unwrap();

    // Prime : seulement sur un dossier accordé.
    let prime = |dossier_id, nature: &str, m| AttribuerPrime {
        dossier_id,
        nature: nature.into(),
        montant_centimes: m,
    };
    assert!(matches!(
        ent.bourses_prime_attribuer_for_actor(
            etab,
            compta,
            "compta",
            prime(d1.id, "internat", 1000)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let d1 = ent
        .bourses_dossier_accorder_for_actor(
            etab,
            compta,
            "compta",
            d1.id,
            AccorderDossier {
                version: 1,
                echelon: 6,
                montant_annuel_centimes: 380_000,
                mode_versement: "famille".into(),
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.bourses_prime_attribuer_for_actor(
            etab,
            compta,
            "compta",
            prime(d1.id, "diamant", 1000)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let p = ent
        .bourses_prime_attribuer_for_actor(etab, compta, "compta", prime(d1.id, "internat", 15_000))
        .await
        .unwrap();
    assert_eq!(p.nature_libelle, "Prime d'internat");
    assert!(matches!(
        ent.bourses_prime_attribuer_for_actor(
            etab,
            compta,
            "compta",
            prime(d1.id, "internat", 100)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Cumul : 380 000 + 15 000 + 5 001 > 400 000.
    assert!(matches!(
        ent.bourses_prime_attribuer_for_actor(
            etab,
            compta,
            "compta",
            prime(d1.id, "merite", 5_001)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(sqlx::query("INSERT INTO brs_prime (id, etablissement_id, dossier_id, eleve_id, nature, montant_centimes, decide_par) VALUES ($1, $2, $3, $4, 'merite', 5001, $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(d1.id).bind(cast.eleve_lea_id).bind(compta).execute(ent.pool_verif()).await.is_err());
    // Famille : la prime de Léa, pas celle des autres foyers.
    assert!(ent
        .bourses_mes_aides_for_actor(etab, cast.parent_lea.user_id, "parent")
        .await
        .unwrap()
        .primes
        .iter()
        .any(|x| x.annee_scolaire == annee && x.montant_centimes == 15_000));
    assert!(!ent
        .bourses_mes_aides_for_actor(etab, cast.parent_tom.user_id, "parent")
        .await
        .unwrap()
        .primes
        .iter()
        .any(|x| x.annee_scolaire == annee));
    let p = ent
        .bourses_prime_annuler_for_actor(
            etab,
            compta,
            "compta",
            p.id,
            MotiverAnnulation {
                motif_code: "erreur_de_saisie".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(p.statut, "annulee");
    assert!(
        ent.bourses_prime_attribuer_for_actor(
            etab,
            compta,
            "compta",
            prime(d1.id, "internat", 15_000)
        )
        .await
        .is_ok(),
        "une prime annulée libère la nature"
    );

    // Recours : sur un dossier refusé seulement ; un seul ouvert ; accepté, il ouvre un dossier de remplacement.
    let recours = |dossier_id| DeposerRecours {
        dossier_id,
        nature: "contestation".into(),
        motif_code: "pieces_nouvelles".into(),
    };
    assert!(matches!(
        ent.bourses_recours_deposer_for_actor(etab, compta, "compta", recours(d2.id))
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let d2 = ent
        .bourses_dossier_refuser_for_actor(
            etab,
            compta,
            "compta",
            d2.id,
            MotiverDossier {
                version: 1,
                motif: "plafond".into(),
                motif_code: Some("plafond_depasse".into()),
            },
        )
        .await
        .unwrap();
    // Sans recours accepté, aucun nouveau dossier pour cet élève dans la campagne.
    assert!(matches!(
        ent.bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: cast.eleve_tom_id,
                reference_externe: None
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let r = ent
        .bourses_recours_deposer_for_actor(etab, compta, "compta", recours(d2.id))
        .await
        .unwrap();
    assert!(matches!(
        ent.bourses_recours_deposer_for_actor(etab, compta, "compta", recours(d2.id))
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(matches!(
        ent.bourses_recours_decider_for_actor(
            etab,
            compta,
            "compta",
            r.id,
            DecisionRecours {
                version: 7,
                accepte: true
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert_eq!(
        ent.bourses_pilotage_for_actor(etab, compta, "compta", camp.id)
            .await
            .unwrap()
            .recours_ouverts,
        1
    );
    let r = ent
        .bourses_recours_decider_for_actor(
            etab,
            compta,
            "compta",
            r.id,
            DecisionRecours {
                version: 1,
                accepte: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(r.statut, "accepte");
    let nouveau = r.dossier_remplacant_id.expect("dossier de remplacement");
    assert!(matches!(
        ent.bourses_recours_decider_for_actor(
            etab,
            compta,
            "compta",
            r.id,
            DecisionRecours {
                version: 2,
                accepte: false
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let dossiers = ent
        .bourses_dossiers_eleve_for_actor(etab, compta, "compta", cast.eleve_tom_id)
        .await
        .unwrap();
    assert!(dossiers
        .iter()
        .any(|d| d.id == nouveau && d.statut == "demande"));
    assert!(
        dossiers
            .iter()
            .any(|d| d.id == d2.id && d.statut == "refusee"),
        "le refus d'origine reste"
    );

    // Pilotage : comptes, montants, taux ; aucun nom.
    let pil = ent
        .bourses_pilotage_for_actor(etab, compta, "compta", camp.id)
        .await
        .unwrap();
    assert_eq!(
        (
            pil.demandes,
            pil.accordees,
            pil.refusees,
            pil.recours_ouverts
        ),
        (1, 1, 1, 0)
    );
    assert_eq!(
        (
            pil.montant_accorde_centimes,
            pil.primes_centimes,
            pil.taux_instruction_pct
        ),
        (380_000, 15_000, 66)
    );
    assert_eq!(pil.par_echelon.len(), 1);
    assert!(!serde_json::to_string(&pil).unwrap().contains("nom"));
    assert!(matches!(
        ent.bourses_pilotage_for_actor(etab, cast.parent_lea.user_id, "parent", camp.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
}

#[test]
fn l_export_csv_du_pilotage_est_exact_et_sans_identite() {
    let v = PilotageVue {
        campagne_id: Uuid::nil(),
        demandes: 3,
        instruction: 2,
        accordees: 5,
        refusees: 1,
        annulees: 0,
        taux_instruction_pct: 75,
        delai_moyen_heures: None,
        montant_accorde_centimes: 123_405,
        par_echelon: vec![EchelonPilotage {
            echelon: 2,
            dossiers: 4,
            montant_centimes: 99_999,
        }],
        primes_centimes: 5,
        recours_ouverts: 1,
    };
    let c = v.en_csv();
    assert!(c.starts_with('\u{feff}'));
    assert!(c.contains("montant_accorde_euros;1234,05\r\n"));
    assert!(c.contains("primes_euros;0,05\r\n"));
    assert!(c.contains("delai_moyen_heures;\r\n"));
    assert!(c.contains("2;4;999,99\r\n"));
    assert!(!c.contains(&Uuid::nil().to_string()));
}
