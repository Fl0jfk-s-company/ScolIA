//! Socle 35 inclusion, lot IN11a : pilotage en lecture (tableau du cycle, statistiques anonymes, relevé de conformité),
//! éprouvé contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{interdit, labo};
use crate::inclusion_in1::ModifierParametres;
use crate::inclusion_in11a::{FiltreConformite, SEUIL_MASQUAGE};
use crate::inclusion_in2::OuvrirDossier;
use crate::inclusion_in5a::PlanifierReunion;
use crate::service::EntDbError;
use chrono::Duration;
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

#[tokio::test]
async fn in11a_tableau_du_cycle_statistiques_masquees_et_conformite() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, prof, compta, par) = (
        cast.direction.user_id,
        cast.prof.user_id,
        cast.compta.user_id,
        cast.parent_lea.user_id,
    );
    let pool = ent.pool_verif();
    let aujourdhui: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();

    // Six élèves fictifs avec un dossier de PPRE ouvert : le tableau et les statistiques les comptent.
    let mut eleves = Vec::new();
    for i in 0..6 {
        let e = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1, $2, $3, 'Pilotage', 'actif')")
            .bind(e).bind(etab).bind(format!("Fictif{i}")).execute(pool).await.unwrap();
        let echeance = Some(aujourdhui + Duration::days(if i == 0 { 0 } else { 10 }));
        ent.inclusion_dossier_ouvrir_for_actor(
            etab,
            dir,
            "direction",
            OuvrirDossier {
                eleve_id: e,
                piste: "ppre".into(),
                echeance,
                besoin_id: None,
            },
        )
        .await
        .unwrap();
        eleves.push(e);
    }

    // Droits : le référent et la direction ; jamais le professeur, la comptabilité ni la famille.
    for (u, r) in [(prof, "prof"), (compta, "compta"), (par, "parent")] {
        assert!(
            interdit(ent.inclusion_tableau_cycle_for_actor(etab, u, r).await),
            "cycle {r}"
        );
        assert!(
            interdit(ent.inclusion_statistiques_for_actor(etab, u, r).await),
            "statistiques {r}"
        );
        assert!(
            interdit(
                ent.inclusion_conformite_for_actor(
                    etab,
                    u,
                    r,
                    FiltreConformite { eleve: eleves[0] }
                )
                .await
            ),
            "conformité {r}"
        );
    }

    // Tableau du cycle : comptes par étape, échéances proches nominatives (tracées), compteurs.
    let avant: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_acces WHERE acteur_user_id = $1 AND objet = 'dossier' AND action = 'lister'")
        .bind(dir).fetch_one(pool).await.unwrap();
    let t = ent
        .inclusion_tableau_cycle_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let ppre = t
        .dossiers
        .iter()
        .find(|c| c.piste == "ppre" && c.etape == "preparation")
        .map(|c| c.nombre)
        .unwrap_or(0);
    assert!(ppre >= 6, "six PPRE en préparation au moins : {ppre}");
    assert!(
        t.echeances
            .iter()
            .filter(|x| eleves.contains(&x.eleve_id))
            .count()
            == 6
    );
    assert!(t
        .echeances
        .iter()
        .all(|x| !x.en_retard || x.echeance < aujourdhui));
    assert!(
        t.echeances
            .windows(2)
            .all(|w| w[0].echeance <= w[1].echeance),
        "triées par échéance"
    );
    assert!([
        t.versions_a_signer,
        t.mesures_non_lues,
        t.mesures_a_relancer,
        t.besoins_en_attente,
        t.signalements_ouverts,
        t.reunions_a_clore,
        t.reunions_a_venir_30j,
        t.accompagnements_en_cours,
        t.accompagnements_sans_plage,
        t.minutes_notifiees,
        t.minutes_planifiees
    ]
    .iter()
    .all(|n| *n >= 0));
    assert!(t.mesures_a_relancer <= t.mesures_non_lues);
    assert!(t.accompagnements_sans_plage <= t.accompagnements_en_cours);
    let apres: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_acces WHERE acteur_user_id = $1 AND objet = 'dossier' AND action = 'lister'")
        .bind(dir).fetch_one(pool).await.unwrap();
    assert!(
        apres > avant,
        "la liste nominative des échéances est tracée"
    );

    // Statistiques anonymes : direction seulement, aucun nom, jamais une cellule de moins de 5 chiffrée, aucun total.
    let s = ent
        .inclusion_statistiques_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let ouverts = s
        .iter()
        .find(|c| c.rubrique == "dossiers_ouverts" && c.cle == "ppre")
        .unwrap();
    assert!(ouverts.nombre.is_some_and(|n| n >= 6));
    assert!(
        s.iter()
            .all(|c| c.nombre.is_none_or(|n| n >= SEUIL_MASQUAGE)),
        "toute cellule chiffrée compte au moins 5 élèves"
    );
    assert!(s.iter().all(|c| c.rubrique != "total"));
    let brut = serde_json::to_string(&s).unwrap();
    assert!(
        !brut.contains("Fictif") && !brut.contains("Pilotage"),
        "aucun nom"
    );

    // Relevé de conformité : étapes, signatures, lectures, sans contenu ; l'élève inconnu n'existe pas.
    let c = ent
        .inclusion_conformite_for_actor(
            etab,
            dir,
            "direction",
            FiltreConformite { eleve: eleves[0] },
        )
        .await
        .unwrap();
    assert_eq!(
        (
            c.dossiers.len(),
            c.dossiers[0].piste.as_str(),
            c.dossiers[0].etape.as_str()
        ),
        (1, "ppre", "preparation")
    );
    assert_eq!(
        (
            c.dossiers[0].numero_version,
            c.dossiers[0].en_vigueur,
            c.dossiers[0].signatures.len(),
            c.dossiers[0].lectures
        ),
        (None, false, 0, 0)
    );
    assert_eq!(
        (
            c.reunions_tenues,
            c.accompagnements_en_cours,
            c.signalements_ouverts
        ),
        (0, 0, 0)
    );
    assert!(introuvable(
        ent.inclusion_conformite_for_actor(
            etab,
            dir,
            "direction",
            FiltreConformite {
                eleve: Uuid::new_v4()
            }
        )
        .await
    ));
    let lue: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_acces WHERE acteur_user_id = $1 AND eleve_id = $2 AND action = 'lire'")
        .bind(dir).bind(eleves[0]).fetch_one(pool).await.unwrap();
    assert_eq!(lue, 1, "la lecture d'un dossier est tracée");
}

#[tokio::test]
async fn in11a_les_delais_regles_par_l_etablissement_sont_appliques() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let pool = ent.pool_verif();
    let aujourdhui: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let e = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1, $2, 'Delais', 'Fictif', 'actif')")
        .bind(e).bind(etab).execute(pool).await.unwrap();
    let echeance = Some(aujourdhui + Duration::days(10));
    ent.inclusion_dossier_ouvrir_for_actor(
        etab,
        dir,
        "direction",
        OuvrirDossier {
            eleve_id: e,
            piste: "ppre".into(),
            echeance,
            besoin_id: None,
        },
    )
    .await
    .unwrap();

    let lu = ent
        .inclusion_parametres_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    ent.inclusion_parametres_modifier_for_actor(
        etab,
        dir,
        "direction",
        ModifierParametres {
            version_lue: lu.version,
            mode_document: lu.mode_document,
            rappel_jours: 5,
            delai_convocation_jours: 7,
            organisation_aesh_code: None,
            organisation_aesh_libelle: None,
        },
    )
    .await
    .unwrap();

    // Rappel à 5 jours : une échéance à 10 jours n'est pas encore listée.
    let t = ent
        .inclusion_tableau_cycle_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(t.horizon_jours, 5);
    assert!(t.echeances.iter().all(|x| x.eleve_id != e));

    // Préavis de 7 jours : signalé sans bloquer à 3 jours, rien à 20 jours.
    let planifier = |dans: i64| PlanifierReunion {
        eleve_id: e,
        nature: "suivi".into(),
        jour: aujourdhui + Duration::days(dans),
        heure: None,
        lieu: None,
        dossier_id: None,
    };
    let court = ent
        .inclusion_reunion_planifier_for_actor(etab, dir, "direction", planifier(3))
        .await
        .unwrap();
    assert_eq!(court.preavis_court, Some(7));
    let large = ent
        .inclusion_reunion_planifier_for_actor(etab, dir, "direction", planifier(20))
        .await
        .unwrap();
    assert_eq!(large.preavis_court, None);
}
