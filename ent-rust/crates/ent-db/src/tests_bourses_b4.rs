//! Socle 26, lot B4 : échéances de versement. Tests d'attaque contre la base locale de test (feature `labo`).

use super::*;
use crate::bourses_b0::{AccorderDossier, CreerCampagne, MotiverDossier, OuvrirDossier};
use crate::bourses_b4::VerserEcheance;
use crate::tests_evaluations::labo;
use chrono::Duration;
use uuid::Uuid;

#[tokio::test]
async fn l_accord_en_mode_famille_se_verse_en_trois_echeances_definitives() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000;
    let cmd = CreerCampagne {
        annee_scolaire: format!("{n}-{}", n + 1),
        libelle: "Échéances".into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(30),
    };
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, compta, "compta", cmd)
        .await
        .unwrap();
    let ouvrir = |eleve| OuvrirDossier {
        campagne_id: camp.id,
        eleve_id: eleve,
        reference_externe: None,
    };
    let d = ent
        .bourses_dossier_ouvrir_for_actor(etab, compta, "compta", ouvrir(cast.eleve_tom_id))
        .await
        .unwrap();
    // Pas d'échéance avant l'accord.
    assert!(matches!(
        ent.bourses_echeances_generer_for_actor(etab, compta, "compta", d.id)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let accord = |version, mode: &str| AccorderDossier {
        version,
        echelon: 3,
        montant_annuel_centimes: 120_001,
        mode_versement: mode.into(),
    };
    let d = ent
        .bourses_dossier_accorder_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            accord(d.version, "famille"),
        )
        .await
        .unwrap();
    // Un parent ne génère ni ne verse.
    assert!(ent
        .bourses_echeances_generer_for_actor(etab, cast.parent_lea.user_id, "parent", d.id)
        .await
        .is_err());
    let e = ent
        .bourses_echeances_generer_for_actor(etab, compta, "compta", d.id)
        .await
        .unwrap();
    assert_eq!(
        e.iter().map(|x| x.montant_centimes).collect::<Vec<_>>(),
        vec![40_001, 40_000, 40_000],
        "au centime près, le reste au premier trimestre"
    );
    assert_eq!(
        e.iter().map(|x| x.trimestre).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert!(e.iter().all(|x| x.statut == "prevue"));
    assert!(
        matches!(
            ent.bourses_echeances_generer_for_actor(etab, compta, "compta", d.id)
                .await,
            Err(EntDbError::Refus(RefusMetier::Conflit, _))
        ),
        "générées une seule fois"
    );
    // Versement : référence obligatoire, définitif.
    let verser = |reference: &str| VerserEcheance {
        versee_le: jour,
        reference: reference.into(),
    };
    assert!(matches!(
        ent.bourses_echeance_verser_for_actor(etab, compta, "compta", e[0].id, verser("  "))
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let v = ent
        .bourses_echeance_verser_for_actor(etab, compta, "compta", e[0].id, verser("VIR-001"))
        .await
        .unwrap();
    assert_eq!(
        (v.statut.as_str(), v.reference_versement.as_deref()),
        ("versee", Some("VIR-001"))
    );
    assert!(matches!(
        ent.bourses_echeance_verser_for_actor(etab, compta, "compta", e[0].id, verser("VIR-002"))
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // L'annulation du dossier annule les échéances prévues, pas celle déjà versée.
    let d = ent
        .bourses_dossiers_eleve_for_actor(etab, compta, "compta", cast.eleve_tom_id)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.campagne_id == camp.id)
        .unwrap();
    ent.bourses_dossier_annuler_for_actor(
        etab,
        compta,
        "compta",
        d.id,
        MotiverDossier {
            version: d.version,
            motif: "Erreur de saisie".into(),
            motif_code: None,
        },
    )
    .await
    .unwrap();
    let apres = ent
        .bourses_echeances_for_actor(etab, compta, "compta", d.id)
        .await
        .unwrap();
    assert_eq!(
        apres.iter().map(|x| x.statut.as_str()).collect::<Vec<_>>(),
        vec!["versee", "annulee", "annulee"]
    );
    assert!(matches!(
        ent.bourses_echeance_verser_for_actor(
            etab,
            compta,
            "compta",
            apres[1].id,
            verser("VIR-003")
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
}

#[tokio::test]
async fn un_accord_en_deduction_n_a_pas_d_echeance_et_la_base_garde_les_versements() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000;
    let cmd = CreerCampagne {
        annee_scolaire: format!("{n}-{}", n + 1),
        libelle: "Déduction".into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(30),
    };
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, compta, "compta", cmd)
        .await
        .unwrap();
    let d = ent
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
    let d = ent
        .bourses_dossier_accorder_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            AccorderDossier {
                version: d.version,
                echelon: 2,
                montant_annuel_centimes: 90_000,
                mode_versement: "deduction".into(),
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.bourses_echeances_generer_for_actor(etab, compta, "compta", d.id)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Un établissement étranger ne voit rien.
    assert!(ent
        .bourses_echeances_for_actor(Uuid::new_v4(), compta, "compta", d.id)
        .await
        .is_err());
    // La base : pas de suppression d'échéance.
    let e = sqlx::query("DELETE FROM brs_echeance WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await;
    assert!(e.is_err() || e.unwrap().rows_affected() == 0);
}

#[tokio::test]
async fn la_famille_lit_les_versements_de_ses_enfants_sans_la_reference_et_la_compta_filtre() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000;
    let cmd = CreerCampagne {
        annee_scolaire: format!("{n}-{}", n + 1),
        libelle: "Lecture famille".into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(30),
    };
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, compta, "compta", cmd)
        .await
        .unwrap();
    let d = ent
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
    let d = ent
        .bourses_dossier_accorder_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            AccorderDossier {
                version: d.version,
                echelon: 4,
                montant_annuel_centimes: 150_000,
                mode_versement: "famille".into(),
            },
        )
        .await
        .unwrap();
    let e = ent
        .bourses_echeances_generer_for_actor(etab, compta, "compta", d.id)
        .await
        .unwrap();
    ent.bourses_echeance_verser_for_actor(
        etab,
        compta,
        "compta",
        e[0].id,
        VerserEcheance {
            versee_le: jour,
            reference: "VIR-SECRET-42".into(),
        },
    )
    .await
    .unwrap();
    // Le responsable de Léa lit ses trois versements ; la référence n'est jamais dans la réponse.
    let mine: Vec<_> = ent
        .bourses_mes_echeances_for_actor(etab, cast.parent_lea.user_id, "parent")
        .await
        .unwrap()
        .into_iter()
        .filter(|x| x.dossier_id == d.id)
        .collect();
    assert_eq!(mine.len(), 3);
    assert_eq!(
        mine.iter().map(|x| x.statut.as_str()).collect::<Vec<_>>(),
        vec!["versee", "prevue", "prevue"]
    );
    assert!(!serde_json::to_string(&mine)
        .unwrap()
        .contains("VIR-SECRET-42"));
    // Le responsable d'un autre élève ne voit rien de ce dossier ; un professeur n'a pas accès.
    let tom = ent
        .bourses_mes_echeances_for_actor(etab, cast.parent_tom.user_id, "parent")
        .await
        .unwrap();
    assert!(tom.iter().all(|x| x.dossier_id != d.id));
    assert!(matches!(
        ent.bourses_mes_echeances_for_actor(etab, compta, "compta")
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Comptabilité : filtre par état et trimestre ; valeurs inconnues refusées ; un parent n'a pas la liste.
    let a_verser = ent
        .bourses_echeances_liste_for_actor(etab, compta, "compta", Some("prevue".into()), Some(2))
        .await
        .unwrap();
    assert!(a_verser
        .iter()
        .any(|x| x.dossier_id == d.id && x.trimestre == 2));
    assert!(a_verser
        .iter()
        .all(|x| x.statut == "prevue" && x.trimestre == 2));
    assert!(
        a_verser
            .iter()
            .filter(|x| x.dossier_id == d.id)
            .all(|x| x.eleve_nom.is_some() && x.eleve_prenom.is_some()),
        "la liste dit à qui verser"
    );
    assert!(matches!(
        ent.bourses_echeances_liste_for_actor(etab, compta, "compta", Some("payee".into()), None)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        ent.bourses_echeances_liste_for_actor(etab, compta, "compta", None, Some(4))
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(ent
        .bourses_echeances_liste_for_actor(etab, cast.parent_lea.user_id, "parent", None, None)
        .await
        .is_err());
}
