//! Socle 49 (paie), lot RH12c : du mois arrêté au calcul (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | liaison d'une nature d'absence à un traitement : droit, valeurs permises, remplacement, journal | `liaison_des_natures_d_absence` |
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
        &corps("conge"),
        t(7, 11),
    )
    .await
    .unwrap();
    let liste = ent
        .paie_liaisons_absence_a(c.etab, c.gest, SEC)
        .await
        .unwrap();
    assert_eq!(
        liste
            .iter()
            .map(|x| (x.nature_code.as_str(), x.traitement.as_str()))
            .collect::<Vec<_>>(),
        vec![("conges_payes", "conge"), ("maladie", "non_remuneree")]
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
    let rubrique = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_rh_rubrique (id, etablissement_id, code, libelle, origine, unite) VALUES ($1, $2, $3, $3, $4, $5)",
    )
    .bind(rubrique)
    .bind(c.etab)
    .bind(code)
    .bind(origine)
    .bind(unite)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_rh_variable (id, etablissement_id, periode_id, salarie_id, rubrique_id, quantite, mois_fait, source_type, \
         etat, cree_par_user_id) VALUES ($1, $2, $3, $4, $5, $6, $7, 'manuelle', 'validee', $8)",
    )
    .bind(Uuid::new_v4())
    .bind(c.etab)
    .bind(periode)
    .bind(salarie)
    .bind(rubrique)
    .bind(quantite)
    .bind(jour(12, 1))
    .bind(c.gest)
    .execute(ent.pool_verif())
    .await
    .unwrap();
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
    let mut corps = CalculerPaieBody { employeur_id: c.employeur, annee: 2026, mois: 11, variables: vec![] };
    en_conflit(ent.paie_lancer_a(c.etab, c.gest, SEC, &corps, t(7, 10)).await);
    corps.mois = 12;
    en_conflit(ent.paie_lancer_a(c.etab, c.gest, SEC, &corps, t(7, 10)).await);
    corps.variables = vec![VariablesSalarie { salarie_id: s.id, saisies_centimes: 100, ..Default::default() }];
    invalide(ent.paie_lancer_a(c.etab, c.gest, SEC, &corps, t(7, 10)).await);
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
