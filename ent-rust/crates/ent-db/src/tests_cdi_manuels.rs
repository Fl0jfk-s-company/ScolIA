//! Socle 45, lot BIB8 (première tranche) : manuels. Tests contre la base locale (feature `labo`).
//! Sans `ENT_DATABASE_URL`, scénario ignoré.

use super::*;
use crate::cdi::*;
use crate::tests_evaluations::labo;
use ent_types::cdi_manuels::*;
use uuid::Uuid;

/// Titre au programme, besoins de la classe, remise, retour sain (élève détaché), dégradation à traiter, non-rendu.
#[tokio::test]
async fn manuels_distribution_et_retour() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, parent) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
    );
    let marque = Uuid::new_v4().simple().to_string();
    let niveau = format!("N-{}", &marque[..8]);
    let (classe, eleve) = (Uuid::new_v4(), Uuid::new_v4());
    let pool = ent.pool_verif();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau)
                 SELECT $1, $2, id, $3, $3, $4 FROM ent_annee_scolaire WHERE etablissement_id = $2 AND courante")
        .bind(classe).bind(etab).bind(&niveau).bind(&niveau).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1,$2,$3,'Zoé','actif')")
        .bind(eleve).bind(etab).bind(&marque).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
                 SELECT $1, $2, annee_id, $3, $4, ent_aujourdhui_etab($2) - 1 FROM ent_classe WHERE id = $4")
        .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(classe).execute(pool).await.unwrap();

    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi {
                id: None,
                libelle: format!("Réserve {marque}"),
                site_id: None,
                salle_id: None,
                actif: true,
            },
        )
        .await
        .unwrap()
        .id;
    let csv = format!("titre;auteur;isbn;nature;nombre;cote\nMaths {marque};;;manuel;2;\n");
    ent.cdi_importer_for_actor(
        etab,
        adm,
        "admin",
        ent_types::cdi_stock::ImportCatalogueCdi {
            csv,
            localisation_id: loc,
            apercu: false,
        },
    )
    .await
    .unwrap();
    let codes: Vec<String> = sqlx::query_scalar("SELECT code_barres FROM ent_exemplaire WHERE etablissement_id = $1 AND localisation_id = $2 ORDER BY code_barres")
        .bind(etab).bind(loc).fetch_all(pool).await.unwrap();
    let reference = ent
        .cdi_manuels_reference_for_actor(etab, adm, "admin")
        .await
        .unwrap();
    let notice = reference
        .notices
        .iter()
        .find(|n| n.libelle.contains(&marque))
        .expect("notice manuel")
        .id;

    assert!(matches!(
        ent.cdi_manuels_reference_for_actor(etab, parent, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));
    let titre = NouveauTitreManuel {
        notice_id: notice,
        niveau: niveau.clone(),
        offre_id: None,
    };
    ent.cdi_manuel_titre_ajouter_for_actor(etab, adm, "admin", titre.clone())
        .await
        .unwrap();
    assert!(
        ent.cdi_manuel_titre_ajouter_for_actor(etab, adm, "admin", titre)
            .await
            .is_err(),
        "déjà au programme"
    );

    let d = ent
        .cdi_manuels_classe_for_actor(etab, adm, "admin", classe)
        .await
        .unwrap();
    assert_eq!(
        (
            d.besoins[0].attendus,
            d.besoins[0].remis,
            d.besoins[0].disponibles,
            d.besoins[0].manque
        ),
        (1, 0, 2, 0)
    );
    let remettre = |code: &str| RemettreManuel {
        eleve_id: eleve,
        code_barres: code.to_string(),
    };
    ent.cdi_manuel_remettre_for_actor(etab, adm, "admin", remettre(&codes[0]))
        .await
        .unwrap();
    assert!(
        ent.cdi_manuel_remettre_for_actor(etab, adm, "admin", remettre(&codes[1]))
            .await
            .is_err(),
        "a déjà ce manuel"
    );
    let exemplaire: (Uuid, i32) = sqlx::query_as(
        "SELECT id, version FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2",
    )
    .bind(etab)
    .bind(&codes[0])
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        ent.cdi_exemplaire_statut_for_actor(
            etab,
            adm,
            "admin",
            exemplaire.0,
            ChangerStatut {
                statut: "disponible".into(),
                motif: None,
                version: exemplaire.1
            }
        )
        .await
        .is_err(),
        "un manuel remis ne redevient pas disponible sans retour"
    );

    assert!(
        ent.cdi_perte_constater_for_actor(
            etab,
            adm,
            "admin",
            ent_types::cdi_lieu::NouvellePerteCdi {
                code_barres: codes[0].clone(),
                nature: "perte".into(),
                note: String::new()
            }
        )
        .await
        .is_err(),
        "un manuel remis ne se déclare pas perdu au comptoir"
    );

    let rendre = |code: &str, etat: &str| RendreManuel {
        code_barres: code.to_string(),
        etat: etat.to_string(),
    };
    assert!(!ent
        .cdi_manuel_rendre_for_actor(etab, adm, "admin", rendre(&codes[0], "bon"))
        .await
        .unwrap());
    let restes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_manuel_remise WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(restes, 0, "retour sain : élève détaché");

    ent.cdi_manuel_remettre_for_actor(etab, adm, "admin", remettre(&codes[0]))
        .await
        .unwrap();
    assert!(ent
        .cdi_manuel_rendre_for_actor(etab, adm, "admin", rendre(&codes[0], "abime"))
        .await
        .unwrap());
    ent.cdi_manuel_remettre_for_actor(etab, adm, "admin", remettre(&codes[1]))
        .await
        .unwrap();
    let d = ent
        .cdi_manuels_classe_for_actor(etab, adm, "admin", classe)
        .await
        .unwrap();
    ent.cdi_manuel_non_rendu_for_actor(etab, adm, "admin", d.eleves[0].remises[0].id)
        .await
        .unwrap();
    let suites = ent
        .cdi_manuels_suites_for_actor(etab, adm, "admin")
        .await
        .unwrap();
    let miennes: Vec<_> = suites
        .iter()
        .filter(|s| s.eleve.contains(&marque))
        .collect();
    assert_eq!(miennes.len(), 2);
    for s in miennes {
        ent.cdi_manuel_classer_for_actor(etab, adm, "admin", s.id)
            .await
            .unwrap();
    }

    // Titre retiré du programme : le manuel encore dehors ne disparaît pas des écrans.
    ent.cdi_manuel_remettre_for_actor(etab, adm, "admin", remettre(&codes[0]))
        .await
        .unwrap();
    let dehors = |l: Vec<SuiteManuelDto>| {
        l.into_iter()
            .filter(|s| s.eleve.contains(&marque))
            .map(|s| s.suite)
            .collect::<Vec<_>>()
    };
    assert!(dehors(
        ent.cdi_manuels_suites_for_actor(etab, adm, "admin")
            .await
            .unwrap()
    )
    .is_empty());
    let titre_id = ent
        .cdi_manuels_reference_for_actor(etab, adm, "admin")
        .await
        .unwrap()
        .titres
        .iter()
        .find(|t| t.niveau == niveau)
        .unwrap()
        .id;
    ent.cdi_manuel_titre_retirer_for_actor(etab, adm, "admin", titre_id)
        .await
        .unwrap();
    assert_eq!(
        dehors(
            ent.cdi_manuels_suites_for_actor(etab, adm, "admin")
                .await
                .unwrap()
        ),
        ["a_rendre"]
    );
}
