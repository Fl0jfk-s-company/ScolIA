//! Socle 49 (paie), lots RH5 et RH22 : recette parallèle et reprise des cumuls (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | K-RH1 à K-RH3 : un résultat officiel identique ne donne aucun écart ; une seule comparaison ouverte par calcul | `import_identique_puis_cloture` |
//! | RHP-189 quarantaine, bulletin manquant, écarts conservés et expliqués, clôture refusée tant qu'un écart est ouvert | `ecarts_quarantaine_explication_cloture` |
//! | Reprise des cumuls : rejouable, refusée après un bulletin validé de l'année | `reprise_des_cumuls` |
//! | personne ne reprend ses propres cumuls ; rien n'est écrit | `pas_ses_propres_cumuls` |
//! | R-RH58 : sans `paie.calculer`, les écarts sur l'impôt et le net restent listés sans montant | `la_direction_ne_lit_pas_les_ecarts_d_impot` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh12::{
    contrat_signe, jour, profil, referentiel_employeur, referentiel_national, EMP,
};
use crate::tests_paie_rh2::droits_contrat;
use ent_types::paie_rh::*;
use ent_types::paie_rh22::*;

struct Banc {
    c: Cadre,
    calcul: CalculPaieDto,
    mat_a: String,
    mat_b: String,
}

/// Deux salariés sous contrat, un calcul d'octobre 2026 sans variable.
async fn banc(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Banc {
    referentiel_national(ent).await;
    let c = cadre(ent, cast).await;
    droits_contrat(ent, cast).await;
    donner(ent, c.etab, c.valid, &["rh.parametrer"]).await;
    donner(ent, c.etab, c.gest, &["paie.calculer", "paie.valider"]).await;
    donner(
        ent,
        c.etab,
        c.valid,
        &["paie.valider", "paie.bulletins.lire"],
    )
    .await;
    let ag_a = agent_de(ent, c.etab, cast.prof.user_id).await;
    let ag_b = agent_de(ent, c.etab, cast.cpe.user_id).await;
    let a = salarie(ent, &c, ag_a).await;
    let b = salarie(ent, &c, ag_b).await;
    let ka = contrat_signe(ent, &c, a.id, jour(9, 1), 250_000).await;
    let kb = contrat_signe(ent, &c, b.id, jour(10, 16), 300_000).await;
    for (k, pop, cl, du) in [
        (ka, "non_cadre", "a1", jour(9, 1)),
        (kb, "cadre", "b2", jour(10, 16)),
    ] {
        ent.paie_profil_affecter_a(c.etab, c.gest, SEC, k, &profil(pop, Some(cl), du), t(7, 12))
            .await
            .unwrap();
    }
    referentiel_employeur(ent, &c, EMP).await;
    let calcul = ent
        .paie_calculer_a(
            c.etab,
            c.gest,
            SEC,
            &CalculerPaieBody {
                employeur_id: c.employeur,
                annee: 2026,
                mois: 10,
                variables: vec![],
            },
            t(10, 9),
        )
        .await
        .unwrap();
    Banc {
        c,
        calcul,
        mat_a: a.matricule,
        mat_b: b.matricule,
    }
}

/// Le résultat « officiel » identique à celui de ScolIA (le cas où la recette est réussie).
fn officiel_identique(b: &Banc) -> ImporterOfficielBody {
    ImporterOfficielBody {
        source_libelle: "Export de l'éditeur (test)".into(),
        bulletins: b
            .calcul
            .bulletins
            .iter()
            .enumerate()
            .map(|(i, x)| OfficielBulletinBody {
                matricule: if i == 0 {
                    b.mat_a.clone()
                } else {
                    b.mat_b.clone()
                },
                brut_centimes: x.brut_centimes,
                net_social_centimes: x.net_social_centimes,
                net_imposable_centimes: x.net_imposable_centimes,
                pas_centimes: x.pas_centimes,
                net_a_payer_centimes: x.net_a_payer_centimes,
                lignes: x
                    .lignes
                    .iter()
                    .map(|l| OfficielLigneBody {
                        rubrique: l.rubrique.clone(),
                        base_centimes: l.base_centimes,
                        montant_sal_centimes: l.montant_sal_centimes,
                        montant_pat_centimes: l.montant_pat_centimes,
                    })
                    .collect(),
            })
            .collect(),
    }
}

#[tokio::test]
async fn import_identique_puis_cloture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let (etab, gest, valid) = (b.c.etab, b.c.gest, b.c.valid);
    assert_eq!(b.calcul.bulletins.len(), 2);
    // Les bulletins sont rendus par numéro ; le matricule suit l'ordre du calcul (a puis b, par date d'entrée du matricule).
    let mut corps = officiel_identique(&b);
    // Sans le droit de calculer : refus ; sans session de gestion, rien ne s'écrit.
    interdit(
        ent.paie_importer_officiel_a(etab, valid, COMPTA, b.calcul.id, &corps, t(10, 13))
            .await,
    );
    // Rapprochement par matricule : on s'assure que chaque matricule du corps désigne bien un bulletin du calcul.
    let matricules: Vec<String> = sqlx::query_scalar(
        "SELECT s.matricule FROM ent_paie_bulletin x JOIN ent_rh_salarie s ON s.id = x.salarie_id WHERE x.calcul_id = $1 ORDER BY x.numero",
    )
    .bind(b.calcul.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    for (o, m) in corps.bulletins.iter_mut().zip(&matricules) {
        o.matricule = m.clone();
    }
    // Données invalides : source trop courte, matricule en double, montant hors bornes.
    let mut mauvais = corps.clone();
    mauvais.source_libelle = "x".into();
    invalide(
        ent.paie_importer_officiel_a(etab, gest, SEC, b.calcul.id, &mauvais, t(10, 13))
            .await,
    );
    let mut mauvais = corps.clone();
    mauvais.bulletins[1].matricule = mauvais.bulletins[0].matricule.clone();
    invalide(
        ent.paie_importer_officiel_a(etab, gest, SEC, b.calcul.id, &mauvais, t(10, 13))
            .await,
    );
    let mut mauvais = corps.clone();
    mauvais.bulletins[0].brut_centimes = i64::MAX;
    invalide(
        ent.paie_importer_officiel_a(etab, gest, SEC, b.calcul.id, &mauvais, t(10, 13))
            .await,
    );
    let r = ent
        .paie_importer_officiel_a(etab, gest, SEC, b.calcul.id, &corps, t(10, 13))
        .await
        .unwrap();
    assert!(r.ecarts.is_empty(), "{:?}", r.ecarts);
    let c = &r.comparaison;
    assert_eq!(
        (
            c.bulletins_scolia,
            c.bulletins_rapproches,
            c.bulletins_quarantaine,
            c.bulletins_manquants
        ),
        (2, 2, 0, 0)
    );
    assert_eq!((c.k1_conformes, c.k3_conformes), (2, 2));
    assert_eq!(c.k2_lignes, c.k2_conformes);
    assert!(c.k2_lignes > 0);
    // Une seule comparaison ouverte par calcul.
    en_conflit(
        ent.paie_importer_officiel_a(etab, gest, SEC, b.calcul.id, &corps, t(10, 14))
            .await,
    );
    // Lecture : droit `paie.bulletins.lire` ; un professeur est refusé.
    let l = ent
        .paie_comparaisons_a(etab, valid, COMPTA, b.calcul.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    interdit(
        ent.paie_comparaison_a(etab, cast.prof.user_id, "prof", c.id)
            .await,
    );
    // Sans écart, la clôture réussit (par le droit de valider) ; rejouée, elle rend la même.
    interdit(
        ent.paie_clore_comparaison_a(etab, cast.prof.user_id, "prof", c.id, t(10, 15))
            .await,
    );
    let close = ent
        .paie_clore_comparaison_a(etab, valid, COMPTA, c.id, t(10, 15))
        .await
        .unwrap();
    assert_eq!(close.etat, "close");
    let encore = ent
        .paie_clore_comparaison_a(etab, valid, COMPTA, c.id, t(10, 16))
        .await
        .unwrap();
    assert_eq!(encore.etat, "close");
    // Une comparaison close ne se supprime ni ne se rouvre (déclencheurs).
    assert!(
        sqlx::query("DELETE FROM ent_paie_comparaison WHERE id = $1")
            .bind(c.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_paie_comparaison SET etat = 'ouverte', clos_par = NULL, clos_le = NULL WHERE id = $1")
            .bind(c.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Les bulletins officiels importés sont en ajout seul.
    assert!(sqlx::query(
        "UPDATE ent_paie_officiel_bulletin SET brut_centimes = 0 WHERE comparaison_id = $1"
    )
    .bind(c.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
}

#[tokio::test]
async fn ecarts_quarantaine_explication_cloture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let (etab, gest, valid) = (b.c.etab, b.c.gest, b.c.valid);
    let matricules: Vec<String> = sqlx::query_scalar(
        "SELECT s.matricule FROM ent_paie_bulletin x JOIN ent_rh_salarie s ON s.id = x.salarie_id WHERE x.calcul_id = $1 ORDER BY x.numero",
    )
    .bind(b.calcul.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    let mut corps = officiel_identique(&b);
    for (o, m) in corps.bulletins.iter_mut().zip(&matricules) {
        o.matricule = m.clone();
    }
    // Premier bulletin : net à payer faux d'un centime (K-RH1) et une ligne fausse de 2 centimes (K-RH2), un de 1 centime toléré.
    corps.bulletins[0].net_a_payer_centimes += 1;
    let rub = corps.bulletins[0].lignes[0].rubrique.clone();
    corps.bulletins[0].lignes[0].montant_sal_centimes += 2;
    if corps.bulletins[0].lignes.len() > 1 {
        corps.bulletins[0].lignes[1].montant_sal_centimes += 1;
    }
    // Deuxième bulletin absent du résultat officiel ; un matricule inconnu en plus.
    let manquant = corps.bulletins.remove(1);
    corps.bulletins.push(OfficielBulletinBody {
        matricule: "INCONNU-1".into(),
        ..manquant.clone()
    });
    let r = ent
        .paie_importer_officiel_a(etab, gest, SEC, b.calcul.id, &corps, t(10, 13))
        .await
        .unwrap();
    let crit: Vec<&str> = r.ecarts.iter().map(|e| e.critere.as_str()).collect();
    assert_eq!(
        crit.iter().filter(|c| **c == "K-RH1").count(),
        1,
        "{:?}",
        r.ecarts
    );
    assert_eq!(
        crit.iter().filter(|c| **c == "K-RH2").count(),
        1,
        "{:?}",
        r.ecarts
    );
    assert_eq!(crit.iter().filter(|c| **c == "quarantaine").count(), 1);
    assert_eq!(
        crit.iter().filter(|c| **c == "manquant_officiel").count(),
        1
    );
    assert!(r
        .ecarts
        .iter()
        .any(|e| e.critere == "K-RH2" && e.champ.starts_with(&rub)));
    let c = r.comparaison.clone();
    assert_eq!(
        (
            c.bulletins_rapproches,
            c.bulletins_quarantaine,
            c.bulletins_manquants
        ),
        (1, 1, 1)
    );
    assert_eq!(c.k1_conformes, 0);
    assert_eq!(c.ecarts_ouverts, 4);
    // Clôture refusée tant qu'un écart est ouvert.
    en_conflit(
        ent.paie_clore_comparaison_a(etab, valid, COMPTA, c.id, t(10, 14))
            .await,
    );
    // Explication : trop courte refusée ; sans le droit refusée ; une fois seulement.
    let premier = r.ecarts[0].id;
    invalide(
        ent.paie_expliquer_ecart_a(
            etab,
            valid,
            COMPTA,
            premier,
            &ExpliquerEcartBody {
                explication: "court".into(),
            },
            t(10, 14),
        )
        .await,
    );
    interdit(
        ent.paie_expliquer_ecart_a(
            etab,
            cast.prof.user_id,
            "prof",
            premier,
            &ExpliquerEcartBody {
                explication: "Erreur d'arrondi du logiciel officiel, acceptée par le cabinet."
                    .into(),
            },
            t(10, 14),
        )
        .await,
    );
    for e in &r.ecarts {
        let x = ent
            .paie_expliquer_ecart_a(
                etab,
                valid,
                COMPTA,
                e.id,
                &ExpliquerEcartBody {
                    explication: "Écart documenté et accepté par le cabinet (test).".into(),
                },
                t(10, 14),
            )
            .await
            .unwrap();
        assert_eq!(x.etat, "explique");
    }
    en_conflit(
        ent.paie_expliquer_ecart_a(
            etab,
            valid,
            COMPTA,
            premier,
            &ExpliquerEcartBody {
                explication: "Seconde explication, refusée (test).".into(),
            },
            t(10, 15),
        )
        .await,
    );
    let d = ent
        .paie_comparaison_a(etab, valid, COMPTA, c.id)
        .await
        .unwrap();
    assert_eq!(
        (d.comparaison.ecarts_ouverts, d.comparaison.ecarts_expliques),
        (0, 4)
    );
    // Un écart expliqué reste dans le tableau : il ne se supprime pas.
    assert!(
        sqlx::query("DELETE FROM ent_paie_ecart WHERE comparaison_id = $1")
            .bind(c.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    let close = ent
        .paie_clore_comparaison_a(etab, valid, COMPTA, c.id, t(10, 16))
        .await
        .unwrap();
    assert_eq!(close.etat, "close");
    // La comparaison close ne s'explique plus ; un nouvel import est de nouveau permis.
    let nouveau = ent
        .paie_importer_officiel_a(
            etab,
            gest,
            SEC,
            b.calcul.id,
            &officiel_identique_avec(&b, &matricules),
            t(10, 17),
        )
        .await
        .unwrap();
    assert!(nouveau.ecarts.is_empty(), "{:?}", nouveau.ecarts);
}

fn officiel_identique_avec(b: &Banc, matricules: &[String]) -> ImporterOfficielBody {
    let mut c = officiel_identique(b);
    for (o, m) in c.bulletins.iter_mut().zip(matricules) {
        o.matricule = m.clone();
    }
    c
}

#[tokio::test]
async fn reprise_des_cumuls() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let (etab, gest, valid) = (b.c.etab, b.c.gest, b.c.valid);
    let corps = ReprendreCumulsBody {
        annee: 2026,
        cumuls: vec![CumulRepriseBody {
            matricule: b.mat_a.clone(),
            code: "brut".into(),
            montant_centimes: 1_500_000,
        }],
    };
    interdit(
        ent.paie_reprendre_cumuls_a(etab, valid, COMPTA, &corps, t(10, 13))
            .await,
    );
    let r = ent
        .paie_reprendre_cumuls_a(etab, gest, SEC, &corps, t(10, 13))
        .await
        .unwrap();
    assert_eq!(r.reprises, 1);
    // Rejouée avec les mêmes valeurs : un seul cumul.
    ent.paie_reprendre_cumuls_a(etab, gest, SEC, &corps, t(10, 14))
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_paie_cumul c JOIN ent_rh_salarie s ON s.id = c.salarie_id WHERE s.matricule = $1 AND c.annee = 2026 AND c.code = 'brut'",
    )
    .bind(&b.mat_a)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
    // Matricule inconnu, code ou année invalides.
    invalide(
        ent.paie_reprendre_cumuls_a(
            etab,
            gest,
            SEC,
            &ReprendreCumulsBody {
                annee: 2026,
                cumuls: vec![CumulRepriseBody {
                    matricule: "INCONNU-9".into(),
                    code: "brut".into(),
                    montant_centimes: 1,
                }],
            },
            t(10, 15),
        )
        .await,
    );
    invalide(
        ent.paie_reprendre_cumuls_a(
            etab,
            gest,
            SEC,
            &ReprendreCumulsBody {
                annee: 1999,
                cumuls: corps.cumuls.clone(),
            },
            t(10, 15),
        )
        .await,
    );
    // Les cumuls repris changent la base du calcul : valider l'ancien calcul est refusé (RH12), on le refait.
    en_conflit(
        ent.paie_valider_a(etab, valid, COMPTA, b.calcul.id, t(10, 16))
            .await,
    );
    ent.paie_annuler_a(
        etab,
        gest,
        SEC,
        b.calcul.id,
        "reprise des cumuls",
        t(10, 16),
    )
    .await
    .unwrap();
    let k = ent
        .paie_calculer_a(
            etab,
            gest,
            SEC,
            &CalculerPaieBody {
                employeur_id: b.c.employeur,
                annee: 2026,
                mois: 10,
                variables: vec![],
            },
            t(10, 16),
        )
        .await
        .unwrap();
    // Après la validation d'un bulletin de l'année, la reprise est refusée pour ce salarié.
    ent.paie_valider_a(etab, valid, COMPTA, k.id, t(10, 16))
        .await
        .unwrap();
    en_conflit(
        ent.paie_reprendre_cumuls_a(etab, gest, SEC, &corps, t(10, 17))
            .await,
    );
}

#[tokio::test]
async fn pas_ses_propres_cumuls() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let (etab, gest) = (b.c.etab, b.c.gest);
    // Le gestionnaire est lui-même salarié.
    let agent = agent_de(&ent, etab, gest).await;
    let moi = salarie(&ent, &b.c, agent).await;
    let cumul = |matricule: &str| CumulRepriseBody {
        matricule: matricule.to_string(),
        code: "brut".into(),
        montant_centimes: 1_500_000,
    };
    interdit(
        ent.paie_reprendre_cumuls_a(
            etab,
            gest,
            SEC,
            &ReprendreCumulsBody {
                annee: 2026,
                cumuls: vec![cumul(&b.mat_a), cumul(&moi.matricule)],
            },
            t(10, 13),
        )
        .await,
    );
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_paie_cumul WHERE etablissement_id = $1 AND salarie_id = $2",
    )
    .bind(etab)
    .bind(moi.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn la_direction_ne_lit_pas_les_ecarts_d_impot() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let (etab, gest, valid) = (b.c.etab, b.c.gest, b.c.valid);
    let matricules: Vec<String> = sqlx::query_scalar(
        "SELECT s.matricule FROM ent_paie_bulletin x JOIN ent_rh_salarie s ON s.id = x.salarie_id WHERE x.calcul_id = $1 ORDER BY x.numero",
    )
    .bind(b.calcul.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    let mut corps = officiel_identique_avec(&b, &matricules);
    corps.bulletins[0].net_a_payer_centimes += 1;
    corps.bulletins[0].pas_centimes += 1;
    corps.bulletins[0].net_imposable_centimes += 1;
    corps.bulletins[0].brut_centimes += 1;
    let r = ent
        .paie_importer_officiel_a(etab, gest, SEC, b.calcul.id, &corps, t(10, 13))
        .await
        .unwrap();
    let vu = ent
        .paie_comparaison_a(etab, valid, COMPTA, r.comparaison.id)
        .await
        .unwrap();
    assert_eq!(vu.ecarts.len(), r.ecarts.len());
    for e in &vu.ecarts {
        let montants = (e.valeur_scolia, e.valeur_officielle, e.ecart_centimes);
        if e.champ == "brut" {
            assert!(montants.0.is_some());
        } else {
            assert_eq!(montants, (None, None, None), "{}", e.champ);
        }
    }
    let pas = vu.ecarts.iter().find(|e| e.champ == "pas").unwrap();
    let explique = ent
        .paie_expliquer_ecart_a(
            etab,
            valid,
            COMPTA,
            pas.id,
            &ExpliquerEcartBody {
                explication: "Écart documenté et accepté par le cabinet (test).".into(),
            },
            t(10, 14),
        )
        .await
        .unwrap();
    assert_eq!(explique.valeur_scolia, None);
    assert_eq!(explique.explication, None);
}
