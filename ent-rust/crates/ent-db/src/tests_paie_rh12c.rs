//! Socle 49 (paie), lot RH12c : du mois arrêté au calcul (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | liaison d'une nature d'absence à un traitement : droit, valeurs permises, remplacement, journal | `liaison_des_natures_d_absence` |
//! | `POST /paie/calculs` exige le mois arrêté et reprend ses variables | `lancer_un_calcul_exige_le_mois_arrete_et_reprend_ses_variables` |
//! | primes de même code additionnées, congé payé sans retenue, absence négative rendue en rappel | `primes_conge_et_rappel` |
//! | le nom accompagne le matricule | `le_nom_du_salarie_accompagne_son_matricule` |
//! | un mois non arrêté ne se calcule pas ; une absence non liée, en jours, ou une variable sans traitement de paie bloquent et se listent | `apercu_et_blocages_du_mois_arrete` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use ent_types::paie_rh12c::*;
use ent_types::paie_rh13a::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

#[tokio::test]
async fn liaison_des_natures_d_absence() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &["paie.calculer", "paie.bulletins.lire"],
    )
    .await;
    let corps = |t: &str| DefinirLiaisonBody {
        traitement: t.into(),
    };
    interdit(
        ent.paie_definir_liaison_absence_a(
            c.etab,
            c.valid,
            COMPTA,
            "maladie",
            &corps("arret"),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.paie_definir_liaison_absence_a(
            c.etab,
            c.gest,
            SEC,
            "maladie",
            &corps("autre"),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.paie_definir_liaison_absence_a(
            c.etab,
            c.gest,
            SEC,
            "Maladie!",
            &corps("arret"),
            t(7, 9),
        )
        .await,
    );
    let l = ent
        .paie_definir_liaison_absence_a(c.etab, c.gest, SEC, "maladie", &corps("arret"), t(7, 9))
        .await
        .unwrap();
    assert_eq!(
        (l.nature_code.as_str(), l.traitement.as_str()),
        ("maladie", "arret")
    );
    ent.paie_definir_liaison_absence_a(
        c.etab,
        c.gest,
        SEC,
        "maladie",
        &corps("non_remuneree"),
        t(7, 10),
    )
    .await
    .unwrap();
    ent.paie_definir_liaison_absence_a(
        c.etab,
        c.gest,
        SEC,
        "conges_payes",
        &corps("sans_retenue"),
        t(7, 11),
    )
    .await
    .unwrap();
    invalide(
        ent.paie_definir_liaison_absence_a(c.etab, c.gest, SEC, "rtt", &corps("conge"), t(7, 11))
            .await,
    );
    let liste = ent
        .paie_liaisons_absence_a(c.etab, c.gest, SEC)
        .await
        .unwrap();
    assert_eq!(
        liste
            .iter()
            .map(|x| (x.nature_code.as_str(), x.traitement.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("conges_payes", "sans_retenue"),
            ("maladie", "non_remuneree")
        ]
    );
    interdit(ent.paie_liaisons_absence_a(c.etab, c.valid, COMPTA).await);
}

async fn variable(
    ent: &PgEnt,
    c: &Cadre,
    periode: Uuid,
    salarie: Uuid,
    code: &str,
    origine: &str,
    unite: &str,
    quantite: i64,
) {
    variable_du(
        ent,
        c,
        periode,
        salarie,
        code,
        origine,
        unite,
        quantite,
        jour(12, 1),
    )
    .await;
}

#[allow(clippy::too_many_arguments)]
async fn variable_du(
    ent: &PgEnt,
    c: &Cadre,
    periode: Uuid,
    salarie: Uuid,
    code: &str,
    origine: &str,
    unite: &str,
    quantite: i64,
    mois_fait: NaiveDate,
) {
    sqlx::query(
        "INSERT INTO ent_rh_rubrique (id, etablissement_id, code, libelle, origine, unite) VALUES ($1, $2, $3, $3, $4, $5) \
         ON CONFLICT (etablissement_id, code) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(c.etab)
    .bind(code)
    .bind(origine)
    .bind(unite)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_rh_variable (id, etablissement_id, periode_id, salarie_id, rubrique_id, quantite, mois_fait, source_type, \
         etat, cree_par_user_id) \
         SELECT $1, $2, $3, $4, r.id, $6, $7, 'manuelle', 'validee', $8 FROM ent_rh_rubrique r \
          WHERE r.etablissement_id = $2 AND r.code = $5",
    )
    .bind(Uuid::new_v4())
    .bind(c.etab)
    .bind(periode)
    .bind(salarie)
    .bind(code)
    .bind(quantite)
    .bind(mois_fait)
    .bind(c.gest)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

async fn arreter_direct(ent: &PgEnt, c: &Cadre, periode: Uuid) {
    sqlx::query(
        "UPDATE ent_rh_periode SET etat = 'arretee', arretee_le = now(), arretee_par_user_id = $2 WHERE id = $1",
    )
    .bind(periode)
    .bind(c.valid)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

#[tokio::test]
async fn primes_conge_et_rappel() {
    use crate::tests_paie_rh12::*;
    use crate::tests_paie_rh2::droits_contrat;
    let Some((ent, cast)) = labo().await else {
        return;
    };
    referentiel_national(&ent).await;
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &[
            "paie.calculer",
            "paie.bulletins.lire",
            "paie.variables.gerer",
        ],
    )
    .await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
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
    referentiel_employeur(&ent, &c, EMP).await;
    for (nature, traitement) in [
        ("sans_solde", "non_remuneree"),
        ("conges_payes", "sans_retenue"),
    ] {
        ent.paie_definir_liaison_absence_a(
            c.etab,
            c.gest,
            SEC,
            nature,
            &DefinirLiaisonBody {
                traitement: traitement.into(),
            },
            t(7, 12),
        )
        .await
        .unwrap();
    }
    let ouvrir = |m: u32| {
        let (ent, c) = (&ent, &c);
        async move {
            ent.rh_ouvrir_periode_a(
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
            .unwrap()
        }
    };
    let simuler = |absences: Vec<AbsenceVariable>| {
        let (ent, c) = (&ent, &c);
        let salarie_id = s.id;
        async move {
            ent.paie_simuler_a(
                c.etab,
                c.gest,
                SEC,
                &SimulerBulletinBody {
                    employeur_id: c.employeur,
                    annee: 2026,
                    mois: 10,
                    variables: VariablesSalarie {
                        salarie_id,
                        absences,
                        ..Default::default()
                    },
                },
            )
            .await
            .unwrap()
            .brut_centimes
        }
    };
    let plein = simuler(vec![]).await;
    let retenue = plein
        - simuler(vec![AbsenceVariable {
            nature: "non_remuneree".into(),
            heures_centiemes: 700,
        }])
        .await;
    assert!(retenue > 0);

    // Septembre : 7 h retenues. Octobre : elles sont annulées, deux primes de la direction, un congé payé.
    let sept = ouvrir(9).await;
    variable_du(
        &ent,
        &c,
        sept.id,
        s.id,
        "absp_sans_solde_h",
        "absence",
        "heure",
        7_000,
        jour(9, 1),
    )
    .await;
    arreter_direct(&ent, &c, sept.id).await;
    let oct = ouvrir(10).await;
    variable_du(
        &ent,
        &c,
        oct.id,
        s.id,
        "absp_sans_solde_h",
        "absence",
        "heure",
        -7_000,
        jour(9, 1),
    )
    .await;
    variable_du(
        &ent,
        &c,
        oct.id,
        s.id,
        "absp_conges_payes_h",
        "absence",
        "heure",
        14_000,
        jour(10, 1),
    )
    .await;
    for montant in [10_000, 5_000] {
        variable_du(
            &ent,
            &c,
            oct.id,
            s.id,
            "prime",
            "prime",
            "centimes",
            montant,
            jour(10, 1),
        )
        .await;
    }
    arreter_direct(&ent, &c, oct.id).await;
    let calcul = ent
        .paie_calculer_periode_a(c.etab, c.gest, SEC, oct.id, t(10, 9))
        .await
        .unwrap();
    assert_eq!(calcul.bulletins[0].brut_centimes, plein + 15_000 + retenue);

    // Novembre : on ne rend pas ce qui n'a pas été retenu ; une ancienne liaison « congé » bloque.
    sqlx::query(
        "INSERT INTO ent_paie_absence_liaison (id, etablissement_id, nature_code, traitement, modifie_par, modifie_le) \
         VALUES ($1, $2, 'rtt', 'conge', $3, now())",
    )
    .bind(Uuid::new_v4())
    .bind(c.etab)
    .bind(c.gest)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let nov = ouvrir(11).await;
    variable_du(
        &ent,
        &c,
        nov.id,
        s.id,
        "absp_sans_solde_h",
        "absence",
        "heure",
        -1_000,
        jour(8, 1),
    )
    .await;
    variable_du(
        &ent,
        &c,
        nov.id,
        s.id,
        "absp_rtt_h",
        "absence",
        "heure",
        7_000,
        jour(11, 1),
    )
    .await;
    arreter_direct(&ent, &c, nov.id).await;
    let texte = ent
        .paie_apercu_periode_a(c.etab, c.gest, SEC, nov.id)
        .await
        .unwrap()
        .blocages
        .join(" | ");
    assert!(
        texte.contains("supérieure à ce qui a été retenu"),
        "{texte}"
    );
    assert!(texte.contains("sans_retenue"), "{texte}");
}

/// Le bouton « Calculer la paie » (`POST /paie/calculs`) suit la même règle que le calcul d'une période : pas de paie sans variables
/// arrêtées, et les variables validées du mois entrent dans les bulletins. Le salarié y porte son nom.
#[tokio::test]
async fn lancer_un_calcul_exige_le_mois_arrete_et_reprend_ses_variables() {
    use crate::tests_paie_rh12::*;
    use crate::tests_paie_rh2::droits_contrat;
    let Some((ent, cast)) = labo().await else {
        return;
    };
    referentiel_national(&ent).await;
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &[
            "paie.calculer",
            "paie.bulletins.lire",
            "paie.variables.gerer",
        ],
    )
    .await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    sqlx::query("UPDATE ent_personne SET nom = 'Fontaine', prenom = 'Maud' WHERE id = (SELECT personne_id FROM ent_agent WHERE id = $1)")
        .bind(agent)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let s = salarie(&ent, &c, agent).await;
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
    referentiel_employeur(&ent, &c, EMP).await;
    let corps = |variables: Vec<VariablesSalarie>| CalculerPaieBody {
        employeur_id: c.employeur,
        annee: 2026,
        mois: 10,
        variables,
    };
    let sans_variable = ent
        .paie_simuler_a(
            c.etab,
            c.gest,
            SEC,
            &SimulerBulletinBody {
                employeur_id: c.employeur,
                annee: 2026,
                mois: 10,
                variables: VariablesSalarie {
                    salarie_id: s.id,
                    ..Default::default()
                },
            },
        )
        .await
        .unwrap();

    // Aucune période pour ce mois, puis une période ouverte : refus, et rien n'est écrit.
    en_conflit(
        ent.paie_lancer_calcul_a(c.etab, c.gest, SEC, &corps(vec![]), t(10, 9))
            .await,
    );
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
    variable(
        &ent,
        &c,
        p.id,
        s.id,
        "prime_test",
        "prime",
        "centimes",
        10_000,
    )
    .await;
    en_conflit(
        ent.paie_lancer_calcul_a(c.etab, c.gest, SEC, &corps(vec![]), t(10, 9))
            .await,
    );
    let calculs: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_paie_calcul WHERE employeur_id = $1")
            .bind(c.employeur)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(calculs, 0);

    sqlx::query(
        "UPDATE ent_rh_periode SET etat = 'arretee', arretee_le = now(), arretee_par_user_id = $2 WHERE id = $1",
    )
    .bind(p.id)
    .bind(c.gest)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Sans le droit de calculer : refus, même mois arrêté. Des variables envoyées à la main : refusées, jamais mêlées aux arrêtées.
    interdit(
        ent.paie_lancer_calcul_a(c.etab, c.valid, COMPTA, &corps(vec![]), t(10, 9))
            .await,
    );
    invalide(
        ent.paie_lancer_calcul_a(
            c.etab,
            c.gest,
            SEC,
            &corps(vec![VariablesSalarie {
                salarie_id: s.id,
                ..Default::default()
            }]),
            t(10, 9),
        )
        .await,
    );
    let k = ent
        .paie_lancer_calcul_a(c.etab, c.gest, SEC, &corps(vec![]), t(10, 9))
        .await
        .unwrap();
    assert_eq!(k.bulletins.len(), 1);
    assert_eq!(
        k.bulletins[0].brut_centimes,
        sans_variable.brut_centimes + 10_000,
        "la prime arrêtée entre dans le brut"
    );
}

/// Un matricule seul ne suffit pas à reconnaître quelqu'un : la liste des salariés et les bulletins d'un calcul portent le nom.
#[tokio::test]
async fn le_nom_du_salarie_accompagne_son_matricule() {
    use crate::tests_paie_rh12::*;
    use crate::tests_paie_rh2::droits_contrat;
    let Some((ent, cast)) = labo().await else {
        return;
    };
    referentiel_national(&ent).await;
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &["paie.calculer", "paie.bulletins.lire"],
    )
    .await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let nommer = |nom: &'static str, prenom: &'static str| {
        let ent = &ent;
        async move {
            sqlx::query("UPDATE ent_personne SET nom = $2, prenom = $3 WHERE id = (SELECT personne_id FROM ent_agent WHERE id = $1)")
                .bind(agent)
                .bind(nom)
                .bind(prenom)
                .execute(ent.pool_verif())
                .await
                .unwrap();
        }
    };
    nommer("Fontaine", "Maud").await;
    let s = salarie(&ent, &c, agent).await;
    assert_eq!(s.nom.as_deref(), Some("Maud Fontaine"), "à l'enrôlement");
    let l = ent.rh_salaries_a(c.etab, c.gest, SEC, None).await.unwrap();
    assert_eq!(l[0].nom.as_deref(), Some("Maud Fontaine"));
    // Personne créée depuis un compte : tout le nom est dans `nom`.
    nommer("Maud Fontaine", "").await;
    let un = ent.rh_salarie_a(c.etab, c.gest, SEC, s.id).await.unwrap();
    assert_eq!(un.nom.as_deref(), Some("Maud Fontaine"));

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
    referentiel_employeur(&ent, &c, EMP).await;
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
    let relu = ent
        .paie_calcul_a(c.etab, c.gest, SEC, calcul.id)
        .await
        .unwrap();
    assert_eq!(
        relu.bulletins[0].salarie_nom.as_deref(),
        Some("Maud Fontaine")
    );
}

#[tokio::test]
async fn apercu_et_blocages_du_mois_arrete() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &[
            "paie.calculer",
            "paie.bulletins.lire",
            "paie.variables.gerer",
        ],
    )
    .await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
    let p = ent
        .rh_ouvrir_periode_a(
            c.etab,
            c.gest,
            SEC,
            &OuvrirPeriodeBody {
                employeur_id: c.employeur,
                mois: jour(12, 1),
            },
            t(7, 9),
        )
        .await
        .unwrap();
    // Période ouverte : ni aperçu ni calcul.
    en_conflit(ent.paie_apercu_periode_a(c.etab, c.gest, SEC, p.id).await);
    en_conflit(
        ent.paie_calculer_periode_a(c.etab, c.gest, SEC, p.id, t(7, 10))
            .await,
    );
    // 08-02 : `POST /paie/calculs` ne contourne ni l'arrêté ni la décision de prime.
    let mut corps = CalculerPaieBody {
        employeur_id: c.employeur,
        annee: 2026,
        mois: 11,
        variables: vec![],
    };
    en_conflit(
        ent.paie_lancer_calcul_a(c.etab, c.gest, SEC, &corps, t(7, 10))
            .await,
    );
    corps.mois = 12;
    en_conflit(
        ent.paie_lancer_calcul_a(c.etab, c.gest, SEC, &corps, t(7, 10))
            .await,
    );
    corps.variables = vec![VariablesSalarie {
        salarie_id: s.id,
        saisies_centimes: 100,
        ..Default::default()
    }];
    invalide(
        ent.paie_lancer_calcul_a(c.etab, c.gest, SEC, &corps, t(7, 10))
            .await,
    );
    interdit(
        ent.paie_apercu_periode_a(c.etab, c.valid, COMPTA, p.id)
            .await,
    );
    assert!(matches!(
        ent.paie_apercu_periode_a(c.etab, c.gest, SEC, Uuid::new_v4())
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    variable(
        &ent,
        &c,
        p.id,
        s.id,
        "absp_maladie_h",
        "absence",
        "heure",
        7_000,
    )
    .await;
    variable(
        &ent,
        &c,
        p.id,
        s.id,
        "absp_sans_solde_j",
        "absence",
        "jour",
        1_000,
    )
    .await;
    variable(
        &ent,
        &c,
        p.id,
        s.id,
        "mission_sortie",
        "mission",
        "centimes",
        5_000,
    )
    .await;
    sqlx::query(
        "UPDATE ent_rh_periode SET etat = 'arretee', arretee_le = now(), arretee_par_user_id = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(p.id)
    .bind(c.valid)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let a = ent
        .paie_apercu_periode_a(c.etab, c.gest, SEC, p.id)
        .await
        .unwrap();
    assert_eq!(a.salaries_avec_variables, 1);
    let texte = a.blocages.join(" | ");
    assert!(texte.contains("maladie"), "{texte}");
    assert!(texte.contains("sans_solde"), "{texte}");
    assert!(texte.contains("mission_sortie"), "{texte}");
    en_conflit(
        ent.paie_calculer_periode_a(c.etab, c.gest, SEC, p.id, t(7, 11))
            .await,
    );
    let lier = |nature: &'static str, t_: &'static str| {
        let ent = &ent;
        let c = &c;
        async move {
            ent.paie_definir_liaison_absence_a(
                c.etab,
                c.gest,
                SEC,
                nature,
                &DefinirLiaisonBody {
                    traitement: t_.into(),
                },
                t(7, 12),
            )
            .await
            .unwrap();
        }
    };
    lier("maladie", "arret").await;
    lier("sans_solde", "non_remuneree").await;
    // Les deux natures sont liées : reste l'absence en jours sans méthode, la variable sans traitement, et (RH13a) l'absence d'un
    // salarié sans contrat ce mois-là.
    let a = ent
        .paie_apercu_periode_a(c.etab, c.gest, SEC, p.id)
        .await
        .unwrap();
    let texte = a.blocages.join(" | ");
    assert!(!texte.contains("à lier"), "{texte}");
    assert!(texte.contains("méthode de retenue"), "{texte}");
    assert!(texte.contains("sans contrat"), "{texte}");
    assert_eq!(a.blocages.len(), 3, "{texte}");
    // Une règle « jours ouvrés » fixe la méthode ; un maintien légal sans arrêt déclaré (ou sans valeurs validées) bloque, jamais ignoré.
    let regle = |m: &str, t_: &str| DefinirRegleBody {
        methode_retenue: m.into(),
        maintien: t_.into(),
    };
    interdit(
        ent.paie_definir_regle_absence_a(
            c.etab,
            c.valid,
            COMPTA,
            "sans_solde",
            &regle("jours_ouvres", "aucun"),
            t(7, 13),
        )
        .await,
    );
    invalide(
        ent.paie_definir_regle_absence_a(
            c.etab,
            c.gest,
            SEC,
            "sans_solde",
            &regle("hasard", "aucun"),
            t(7, 13),
        )
        .await,
    );
    ent.paie_definir_regle_absence_a(
        c.etab,
        c.gest,
        SEC,
        "sans_solde",
        &regle("jours_ouvres", "aucun"),
        t(7, 13),
    )
    .await
    .unwrap();
    let a = ent
        .paie_apercu_periode_a(c.etab, c.gest, SEC, p.id)
        .await
        .unwrap();
    // Reste la variable sans traitement et l'absence d'un salarié sans contrat (le maintien et les jours se calculent sur le contrat).
    assert_eq!(a.blocages.len(), 2, "{:?}", a.blocages);
    ent.paie_definir_regle_absence_a(
        c.etab,
        c.gest,
        SEC,
        "maladie",
        &regle("heures_reelles", "legal"),
        t(7, 14),
    )
    .await
    .unwrap();
    let a = ent
        .paie_apercu_periode_a(c.etab, c.gest, SEC, p.id)
        .await
        .unwrap();
    // Sans contrat ce mois-là, le maintien légal ne se calcule pas : le blocage du contrat passe d'abord (le maintien est couvert par
    // `tests_paie_rh13a`).
    assert!(
        a.blocages.join(" | ").contains("sans contrat"),
        "{:?}",
        a.blocages
    );
}
