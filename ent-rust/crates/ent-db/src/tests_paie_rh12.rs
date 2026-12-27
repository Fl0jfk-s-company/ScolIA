//! Socle 49 (paie), lot RH12b : enregistrement des bulletins, référentiel à date, validation, cumuls (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | RHP-283 profil de cotisation d'un contrat signé, sans chevauchement | `profil_regles` |
//! | RHP-284/285/286 pré-contrôle, simulation sans effet, calcul tout-ou-rien, un calcul vivant par mois | `calcul_validation_cumuls` |
//! | RHP-288 validation par une autre personne, cumuls, rejeu, intangibilité, annulation d'un calcul non validé | `calcul_validation_cumuls`, `anomalie_bloquante` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdi, droits_contrat, signature};
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

pub(crate) fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

/// Valeurs d'essai du référentiel (jamais celles du droit : `K-RH10`).
const NAT: &[(&str, &str, i64)] = &[
    ("plafond_ss_mensuel", "", 400_500),
    ("plafond_ss_horaire", "", 2_600),
    ("smic_horaire", "", 1_202),
    ("heures_temps_plein_mensuelles", "", 15_167),
    ("pss_multiple_t2", "", 8_000_000),
    ("pss_multiple_chomage", "", 4_000_000),
    ("pss_multiple_csg", "", 4_000_000),
    ("rgdu_tmin", "", 20_000),
    ("rgdu_tdelta_moins_50", "", 378_100),
    ("rgdu_tdelta_50_et_plus", "", 382_100),
    ("rgdu_puissance", "", 1_750_000),
    ("rgdu_seuil_smic", "", 3_000_000),
    ("rgdu_smic_horaire", "", 1_202),
    ("rgdu_at_mp_max", "", 4_900),
    ("rgdu_retraite_compl_max", "", 60_100),
    ("apprenti_seuil_smic_anterieur", "", 790_000),
    ("exoneration_ir_apprenti_plafond", "", 2_187_600),
    ("taux_csg_deductible", "", 68_000),
    ("taux_csg_non_deductible", "", 24_000),
    ("taux_crds", "", 5_000),
    ("abattement_csg_crds", "", 17_500),
    ("taux_vieillesse_plafonnee_sal", "", 69_000),
    ("taux_vieillesse_plafonnee_pat", "", 85_500),
    ("taux_vieillesse_deplafonnee_sal", "", 4_000),
    ("taux_vieillesse_deplafonnee_pat", "", 20_200),
    ("taux_maladie_pat", "", 70_000),
    ("taux_maladie_pat_haut", "", 130_000),
    ("seuil_maladie_pat_smic", "", 2_500_000),
    ("taux_allocations_familiales_pat", "", 34_500),
    ("taux_allocations_familiales_pat_haut", "", 52_500),
    ("seuil_allocations_familiales_smic", "", 3_500_000),
    ("taux_chomage_pat", "", 40_500),
    ("taux_ags_pat", "", 2_500),
    ("taux_retraite_compl_sal", "t1", 31_500),
    ("taux_retraite_compl_sal", "t2", 86_400),
    ("taux_retraite_compl_sal", "ceg_t1", 8_600),
    ("taux_retraite_compl_sal", "ceg_t2", 10_800),
    ("taux_retraite_compl_sal", "cet", 1_400),
    ("taux_retraite_compl_pat", "t1", 47_200),
    ("taux_retraite_compl_pat", "t2", 129_500),
    ("taux_retraite_compl_pat", "ceg_t1", 12_900),
    ("taux_retraite_compl_pat", "ceg_t2", 16_200),
    ("taux_retraite_compl_pat", "cet", 2_100),
    ("taux_apec_sal", "", 240),
    ("taux_apec_pat", "", 360),
    ("taux_fnal_moins_50", "", 1_000),
    ("taux_fnal_50_et_plus", "", 5_000),
    ("taux_csa", "", 3_000),
    ("taux_formation_moins_11", "", 5_500),
    ("taux_formation_11_et_plus", "", 10_000),
    ("taux_dialogue_social", "", 160),
    ("taux_cpf_cdd", "", 10_000),
    ("seuil_effectif_11", "", 11),
    ("seuil_effectif_50", "", 50),
    ("apprenti_seuil_smic", "", 790_000),
    ("stagiaire_taux_franchise", "", 150_000),
    ("hs_reduction_sal_taux", "", 111_310),
    ("hs_exoneration_ir_plafond", "", 750_000),
    ("contingent_heures_sup", "", 22_000),
    ("grille_neutre_pas", "0", 0),
    ("grille_neutre_pas", "1620", 5_000),
    ("grille_neutre_pas", "1683", 13_000),
    ("grille_neutre_pas", "1791", 21_000),
    ("grille_neutre_pas", "1911", 29_000),
    ("grille_neutre_pas", "2042", 35_000),
    ("grille_neutre_pas", "2151", 41_000),
    ("grille_neutre_pas", "2294", 53_000),
    ("grille_neutre_pas", "2714", 75_000),
    ("grille_neutre_pas", "2912", 99_000),
    ("grille_neutre_pas", "3340", 119_000),
    ("grille_neutre_pas", "4500", 150_000),
    ("ccn_prime_anciennete", "3", 10_000),
    ("ccn_prime_anciennete", "6", 20_000),
    ("ccn_prime_anciennete", "9", 30_000),
    ("ccn_minimum_hierarchique", "a1", 182_500),
    ("ccn_minimum_hierarchique", "b2", 210_000),
];

pub(crate) const EMP: &[(&str, &str, i64)] = &[
    ("taux_at_mp", "", 11_000),
    ("versement_mobilite_taux", "", 17_500),
    ("effectif_moyen", "", 30),
    ("prevoyance_taux_sal", "cadre", 8_000),
    ("prevoyance_taux_sal", "non_cadre", 5_000),
    ("prevoyance_taux_pat", "cadre", 15_000),
    ("prevoyance_taux_pat", "non_cadre", 10_000),
    ("mutuelle_part_pat", "", 2_500),
    ("mutuelle_montant_sal", "", 2_500),
];

/// Publie le référentiel national d'essai (deux comptes fictifs de la plateforme).
pub(crate) async fn referentiel_national(ent: &PgEnt) {
    for (code, cle, valeur) in NAT {
        let id = ent
            .paie_parametre_saisir(
                &SaisirParametreBody {
                    code: (*code).into(),
                    cle: (*cle).into(),
                    idcc: code.starts_with("ccn_").then(|| "3218".to_string()),
                    valeur: *valeur,
                    du: jour(1, 1),
                    au: None,
                    source_texte: "Valeur d'essai (test RH12b)".into(),
                    source_url: None,
                },
                "Équipe paie A",
                t(9, 8),
            )
            .await
            .unwrap_or_else(|e| panic!("saisie {code}/{cle} : {e:?}"));
        ent.paie_parametre_valider(id, "Équipe paie B", t(9, 9))
            .await
            .unwrap_or_else(|e| panic!("validation {code}/{cle} : {e:?}"));
    }
}

pub(crate) async fn referentiel_employeur(ent: &PgEnt, c: &Cadre, codes: &[(&str, &str, i64)]) {
    for (code, cle, valeur) in codes {
        let id = ent
            .rh_param_employeur_saisir_a(
                c.etab,
                c.gest,
                SEC,
                &SaisirParamEmployeurBody {
                    employeur_id: c.employeur,
                    code: (*code).into(),
                    cle: (*cle).into(),
                    valeur: *valeur,
                    du: jour(1, 1),
                    au: None,
                    source_texte: "Notification (test RH12b)".into(),
                    source_url: None,
                },
                t(9, 8),
            )
            .await
            .unwrap_or_else(|e| panic!("saisie employeur {code}/{cle} : {e:?}"));
        ent.rh_param_employeur_valider_a(c.etab, c.valid, COMPTA, id, t(9, 9))
            .await
            .unwrap_or_else(|e| panic!("validation employeur {code}/{cle} : {e:?}"));
    }
}

pub(crate) fn profil(
    population: &str,
    classification: Option<&str>,
    du: NaiveDate,
) -> AffecterProfilBody {
    AffecterProfilBody {
        du,
        population: population.into(),
        classification: classification.map(str::to_string),
        couvert_prevoyance: true,
        couvert_mutuelle: population == "non_cadre",
    }
}

/// Un contrat CDI signé avec sa rémunération ; rend l'identifiant du contrat.
pub(crate) async fn contrat_signe(
    ent: &PgEnt,
    c: &Cadre,
    salarie: Uuid,
    du: NaiveDate,
    salaire: i64,
) -> Uuid {
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, salarie, &cdi(du), t(7, 9))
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
            salaire_base_mensuel_centimes: salaire,
            taux_horaire_centimes: None,
        },
        t(7, 11),
    )
    .await
    .unwrap();
    k.id
}

#[tokio::test]
async fn profil_regles() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["paie.calculer"]).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    // Contrat non signé : pas de profil.
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    invalide(
        ent.paie_profil_affecter_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &profil("non_cadre", Some("a1"), jour(9, 1)),
            t(7, 10),
        )
        .await,
    );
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
    // Sans le droit.
    interdit(
        ent.paie_profil_affecter_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &profil("non_cadre", Some("a1"), jour(9, 1)),
            t(7, 10),
        )
        .await,
    );
    // R-RH62 : le salarié du contrat, même habilité, ne fixe pas son propre profil de cotisation (audit du 2026-12-22, 08-01).
    donner(&ent, c.etab, cast.prof.user_id, &["paie.calculer"]).await;
    interdit(
        ent.paie_profil_affecter_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            k.id,
            &profil("cadre", Some("a1"), jour(9, 1)),
            t(7, 10),
        )
        .await,
    );
    // Population inconnue ; classification interdite pour un apprenti.
    invalide(
        ent.paie_profil_affecter_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &profil("autre", None, jour(9, 1)),
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.paie_profil_affecter_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &profil("apprenti", Some("a1"), jour(9, 1)),
            t(7, 10),
        )
        .await,
    );
    let p = ent
        .paie_profil_affecter_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &profil("non_cadre", Some("a1"), jour(9, 1)),
            t(7, 10),
        )
        .await
        .unwrap();
    assert_eq!(p.population, "non_cadre");
    // Même date ou date antérieure : conflit ; plus tard : le profil en cours est fermé la veille.
    en_conflit(
        ent.paie_profil_affecter_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &profil("cadre", Some("b2"), jour(9, 1)),
            t(7, 11),
        )
        .await,
    );
    en_conflit(
        ent.paie_profil_affecter_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &profil("cadre", Some("b2"), jour(8, 1)),
            t(7, 11),
        )
        .await,
    );
    ent.paie_profil_affecter_a(
        c.etab,
        c.gest,
        SEC,
        k.id,
        &profil("cadre", Some("b2"), jour(11, 1)),
        t(7, 12),
    )
    .await
    .unwrap();
    let au: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT au FROM ent_paie_profil WHERE contrat_id = $1 AND population = 'non_cadre'",
    )
    .bind(k.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(au, Some(jour(10, 31)));
}

#[tokio::test]
async fn calcul_validation_cumuls() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    referentiel_national(&ent).await;
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    // Le secrétariat lance, la comptabilité valide ; le secrétariat a aussi le droit de valider (pour tester « une autre personne »).
    donner(&ent, c.etab, c.gest, &["paie.calculer", "paie.valider"]).await;
    donner(
        &ent,
        c.etab,
        c.valid,
        &["paie.valider", "paie.bulletins.lire"],
    )
    .await;
    let ag_a = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let ag_b = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let a = salarie(&ent, &c, ag_a).await;
    let b = salarie(&ent, &c, ag_b).await;
    let ka = contrat_signe(&ent, &c, a.id, jour(9, 1), 250_000).await;
    let kb = contrat_signe(&ent, &c, b.id, jour(10, 16), 300_000).await;

    let (oct_prec, oct) = (
        ent.paie_precontrole_a(c.etab, c.gest, SEC, c.employeur, 2026, 10)
            .await
            .unwrap(),
        CalculerPaieBody {
            employeur_id: c.employeur,
            annee: 2026,
            mois: 10,
            variables: vec![VariablesSalarie {
                salarie_id: a.id,
                absences: vec![AbsenceVariable {
                    nature: "non_remuneree".into(),
                    heures_centiemes: 3_500,
                }],
                primes: vec![PrimeVariable {
                    code: "prime_test".into(),
                    montant_centimes: 10_000,
                    soumise: true,
                }],
                ..Default::default()
            }],
        },
    );
    // Sans le droit : refus.
    interdit(
        ent.paie_precontrole_a(c.etab, c.valid, COMPTA, c.employeur, 2026, 10)
            .await,
    );
    interdit(
        ent.paie_calculer_a(c.etab, c.valid, COMPTA, &oct, t(10, 9))
            .await,
    );
    // Profils absents : le pré-contrôle les signale et le calcul est refusé, sans rien écrire.
    assert_eq!(
        oct_prec.salaries_sous_contrat, 0,
        "aucun dossier complet sans profil"
    );
    assert_eq!(oct_prec.manques.len(), 2, "{oct_prec:?}");
    invalide_ou_conflit(
        ent.paie_calculer_a(c.etab, c.gest, SEC, &oct, t(10, 9))
            .await,
    );
    ent.paie_profil_affecter_a(
        c.etab,
        c.gest,
        SEC,
        ka,
        &profil("non_cadre", Some("a1"), jour(9, 1)),
        t(7, 12),
    )
    .await
    .unwrap();
    ent.paie_profil_affecter_a(
        c.etab,
        c.gest,
        SEC,
        kb,
        &profil("cadre", Some("b2"), jour(10, 16)),
        t(7, 12),
    )
    .await
    .unwrap();
    // Paramètres de l'employeur absents : signalés.
    let p = ent
        .paie_precontrole_a(c.etab, c.gest, SEC, c.employeur, 2026, 10)
        .await
        .unwrap();
    assert!(p.manques.is_empty(), "{p:?}");
    assert!(!p.parametres_absents.is_empty());
    invalide_ou_conflit(
        ent.paie_calculer_a(c.etab, c.gest, SEC, &oct, t(10, 9))
            .await,
    );
    referentiel_employeur(&ent, &c, EMP).await;
    let p = ent
        .paie_precontrole_a(c.etab, c.gest, SEC, c.employeur, 2026, 10)
        .await
        .unwrap();
    assert!(
        p.manques.is_empty() && p.parametres_absents.is_empty(),
        "{p:?}"
    );

    // Simulation : un bulletin, rien d'écrit.
    let sim = ent
        .paie_simuler_a(
            c.etab,
            c.gest,
            SEC,
            &SimulerBulletinBody {
                employeur_id: c.employeur,
                annee: 2026,
                mois: 10,
                variables: oct.variables[0].clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(sim.brut_centimes, 202_309);
    assert!(sim.id.is_none());
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_paie_calcul WHERE employeur_id = $1")
        .bind(c.employeur)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0);

    // Calcul d'octobre.
    let k_oct = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &oct, t(10, 9))
        .await
        .unwrap();
    assert_eq!(k_oct.etat, "calcule");
    assert_eq!(k_oct.bulletins.len(), 2);
    let ba = k_oct
        .bulletins
        .iter()
        .find(|x| x.salarie_id == a.id)
        .unwrap();
    let bb = k_oct
        .bulletins
        .iter()
        .find(|x| x.salarie_id == b.id)
        .unwrap();
    assert_eq!(ba.brut_centimes, 202_309);
    assert_eq!(
        ba.empreinte, sim.empreinte,
        "la simulation donne le même bulletin"
    );
    assert_eq!(bb.brut_centimes, 154_839, "prorata 16/31");
    assert!(ba.net_a_payer_centimes > 0 && ba.net_a_payer_centimes < ba.brut_centimes);
    // Un seul calcul vivant par mois.
    en_conflit(
        ent.paie_calculer_a(c.etab, c.gest, SEC, &oct, t(10, 10))
            .await,
    );
    // Le mois suivant attend la validation du précédent.
    let nov = CalculerPaieBody {
        employeur_id: c.employeur,
        annee: 2026,
        mois: 11,
        variables: vec![],
    };
    en_conflit(
        ent.paie_calculer_a(c.etab, c.gest, SEC, &nov, t(10, 11))
            .await,
    );
    // Lecture réservée à qui établit la paie : un compte direction avec la seule consultation motivée n'a ni les bulletins de
    // tous, ni la liste des calculs, ni le journal (net et impôt de chacun, R-RH58).
    let dir = cast.direction.user_id;
    donner(&ent, c.etab, dir, &["paie.bulletins.lire"]).await;
    interdit(ent.paie_calcul_a(c.etab, dir, "direction", k_oct.id).await);
    interdit(ent.paie_calculs_a(c.etab, dir, "direction").await);
    interdit(ent.paie_journal_a(c.etab, dir, "direction", k_oct.id).await);
    interdit(
        ent.paie_comparaisons_a(c.etab, dir, "direction", k_oct.id)
            .await,
    );
    let relu = ent
        .paie_calcul_a(c.etab, c.gest, SEC, k_oct.id)
        .await
        .unwrap();
    assert_eq!(relu.bulletins.len(), 2);
    assert_eq!(
        relu.bulletins
            .iter()
            .find(|x| x.salarie_id == a.id)
            .unwrap()
            .empreinte,
        ba.empreinte
    );
    ent.paie_rejouer_a(c.etab, c.valid, COMPTA, ba.id.unwrap())
        .await
        .unwrap();

    // Validation : pas par celui qui a lancé, pas sans le droit.
    invalide(
        ent.paie_valider_a(c.etab, c.gest, SEC, k_oct.id, t(10, 12))
            .await,
    );
    // RH16b : la validation dépose aussitôt les bulletins au coffre des salariés (un par bulletin, rejouable).
    donner(
        &ent,
        c.etab,
        c.valid,
        &["paie.valider", "documents.emettre"],
    )
    .await;
    let rendu = crate::documents_pdf::RenduPdfDocuments;
    let cachet = CachetDepot;
    let moteur = crate::documents_repo::Moteur {
        rendu: &rendu,
        cachet: &cachet,
        url_verification: "https://test.scolia.fr/verifier",
    };
    let acteur = crate::Acteur {
        etablissement_id: c.etab,
        user_id: c.valid,
        role: COMPTA,
    };
    let (v, depot) = ent
        .paie_valider_et_deposer_a(&acteur, k_oct.id, t(10, 12), &moteur)
        .await
        .unwrap();
    assert_eq!(v.etat, "valide");
    let depot = depot.unwrap();
    assert_eq!((depot.deposes, depot.deja_deposes), (2, 0));
    let rejeu = ent
        .rh_deposer_bulletins_a(&acteur, k_oct.id, &moteur)
        .await
        .unwrap();
    assert_eq!((rejeu.deposes, rejeu.deja_deposes), (0, 2));
    // Annuler après validation : refus.
    en_conflit(
        ent.paie_annuler_a(c.etab, c.gest, SEC, k_oct.id, "erreur de saisie", t(10, 13))
            .await,
    );
    // Cumuls de l'année.
    let cumul_brut: i64 = sqlx::query_scalar(
        "SELECT montant_centimes FROM ent_paie_cumul WHERE etablissement_id = $1 AND salarie_id = $2 AND annee = 2026 AND code = 'brut'",
    )
    .bind(c.etab)
    .bind(a.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(cumul_brut, 202_309);

    // Intangibilité : bulletin, ligne et calcul validé ne se modifient ni ne se suppriment.
    let pool = ent.pool_verif();
    for sql in [
        "UPDATE ent_paie_bulletin SET brut_centimes = 1 WHERE id = $1",
        "DELETE FROM ent_paie_bulletin WHERE id = $1",
        "UPDATE ent_paie_bulletin_ligne SET montant_sal_centimes = 1 WHERE bulletin_id = $1",
        "DELETE FROM ent_paie_bulletin_ligne WHERE bulletin_id = $1",
    ] {
        let r = sqlx::query(sql).bind(ba.id.unwrap()).execute(pool).await;
        assert!(r.is_err(), "{sql} aurait dû être refusé");
    }
    for sql in [
        "UPDATE ent_paie_calcul SET etat = 'annule' WHERE id = $1",
        "DELETE FROM ent_paie_calcul WHERE id = $1",
    ] {
        let r = sqlx::query(sql).bind(k_oct.id).execute(pool).await;
        assert!(r.is_err(), "{sql} aurait dû être refusé");
    }

    // Novembre s'appuie sur les cumuls d'octobre.
    let k_nov = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &nov, t(11, 9))
        .await
        .unwrap();
    let v = ent
        .paie_valider_a(c.etab, c.valid, COMPTA, k_nov.id, t(11, 12))
        .await
        .unwrap();
    assert_eq!(v.etat, "valide");
    let nov_brut = k_nov
        .bulletins
        .iter()
        .find(|x| x.salarie_id == a.id)
        .unwrap()
        .brut_centimes;
    let cumul_brut: i64 = sqlx::query_scalar(
        "SELECT montant_centimes FROM ent_paie_cumul WHERE etablissement_id = $1 AND salarie_id = $2 AND annee = 2026 AND code = 'brut'",
    )
    .bind(c.etab)
    .bind(a.id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(cumul_brut, 202_309 + nov_brut);

    // Une nouvelle version du référentiel ne change pas un bulletin déjà enregistré : le rejeu reste identique.
    let id = ent
        .paie_parametre_saisir(
            &SaisirParametreBody {
                code: "smic_horaire".into(),
                cle: String::new(),
                idcc: None,
                valeur: 1_300,
                du: jour(12, 1),
                au: None,
                source_texte: "Valeur d'essai (test RH12b)".into(),
                source_url: None,
            },
            "Équipe paie A",
            t(12, 8),
        )
        .await
        .unwrap();
    ent.paie_parametre_valider(id, "Équipe paie B", t(12, 9))
        .await
        .unwrap();
    ent.paie_rejouer_a(c.etab, c.valid, COMPTA, ba.id.unwrap())
        .await
        .unwrap();
    // Rétablit la valeur d'essai pour les autres tests.
    let id = ent
        .paie_parametre_saisir(
            &SaisirParametreBody {
                code: "smic_horaire".into(),
                cle: String::new(),
                idcc: None,
                valeur: 1_202,
                du: jour(12, 1),
                au: None,
                source_texte: "Valeur d'essai (test RH12b)".into(),
                source_url: None,
            },
            "Équipe paie A",
            t(12, 8),
        )
        .await
        .unwrap();
    ent.paie_parametre_valider(id, "Équipe paie B", t(12, 9))
        .await
        .unwrap();
}

/// Une saisie énorme rend le net négatif : anomalie bloquante, validation refusée, annulation motivée puis recalcul.
#[tokio::test]
async fn anomalie_bloquante() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    referentiel_national(&ent).await;
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.valid,
        &["rh.parametrer", "paie.valider", "paie.bulletins.lire"],
    )
    .await;
    donner(&ent, c.etab, c.gest, &["paie.calculer"]).await;
    referentiel_employeur(&ent, &c, EMP).await;
    let ag = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, ag).await;
    let k = contrat_signe(&ent, &c, s.id, jour(9, 1), 250_000).await;
    ent.paie_profil_affecter_a(
        c.etab,
        c.gest,
        SEC,
        k,
        &profil("non_cadre", Some("a1"), jour(9, 1)),
        t(7, 12),
    )
    .await
    .unwrap();
    let corps = |saisies: i64| CalculerPaieBody {
        employeur_id: c.employeur,
        annee: 2026,
        mois: 10,
        variables: vec![VariablesSalarie {
            salarie_id: s.id,
            saisies_centimes: saisies,
            ..Default::default()
        }],
    };
    let k1 = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &corps(10_000_000), t(10, 9))
        .await
        .unwrap();
    assert!(
        k1.bulletins[0]
            .anomalies
            .iter()
            .any(|a| a.gravite == "bloquante"),
        "{:?}",
        k1.bulletins[0].anomalies
    );
    en_conflit(
        ent.paie_valider_a(c.etab, c.valid, COMPTA, k1.id, t(10, 10))
            .await,
    );
    // Annulation : motif obligatoire.
    invalide(
        ent.paie_annuler_a(c.etab, c.gest, SEC, k1.id, "x", t(10, 11))
            .await,
    );
    ent.paie_annuler_a(
        c.etab,
        c.gest,
        SEC,
        k1.id,
        "saisie sur salaire erronée",
        t(10, 11),
    )
    .await
    .unwrap();
    let k2 = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &corps(0), t(10, 12))
        .await
        .unwrap();
    assert!(k2.bulletins[0]
        .anomalies
        .iter()
        .all(|a| a.gravite != "bloquante"));
    // R-RH62 : le salarié du calcul, même habilité, ne valide pas sa propre paie (audit du 2026-12-22, 08-01).
    donner(&ent, c.etab, cast.prof.user_id, &["paie.valider"]).await;
    invalide(
        ent.paie_valider_a(c.etab, cast.prof.user_id, "prof", k2.id, t(10, 13))
            .await,
    );
    ent.paie_valider_a(c.etab, c.valid, COMPTA, k2.id, t(10, 13))
        .await
        .unwrap();
}

fn invalide_ou_conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(
            &r,
            Err(EntDbError::Refus(..) | EntDbError::ConflitDossierDetail(_))
        ),
        "attendu un refus métier : {r:?}"
    );
}

struct CachetDepot;

impl crate::documents::CachetEtablissement for CachetDepot {
    fn sceller(
        &self,
        _: Uuid,
        pdf: &[u8],
    ) -> Result<crate::documents::Scelle, crate::documents::ErreurCachet> {
        Ok(crate::documents::Scelle {
            octets: pdf.to_vec(),
            cle_ref: "cle-test".into(),
        })
    }
}
