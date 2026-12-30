//! Socle 45 : kits, campagnes, échanges, accusé de réception et avis confirmés. Sans `ENT_DATABASE_URL`, scénario ignoré.

use super::*;
use crate::cdi::*;
use crate::tests_evaluations::labo;
use ent_types::cdi_avis::*;
use ent_types::cdi_manuels::*;
use uuid::Uuid;

#[tokio::test]
async fn manuels_kits_campagne_accuse_et_avis() {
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
    let niveau = format!("K-{}", &marque[..8]);
    let (classe, eleve) = (Uuid::new_v4(), Uuid::new_v4());
    let pool = ent.pool_verif();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau)
                 SELECT $1, $2, id, $3, $3, $4 FROM ent_annee_scolaire WHERE etablissement_id = $2 AND courante")
        .bind(classe).bind(etab).bind(&niveau).bind(&niveau).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status) VALUES ($1,$2,$3,'Yan','actif')")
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
    let csv = format!("titre;auteur;isbn;nature;nombre;cote\nSVT {marque};;;manuel;1;\n");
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
    let notice = ent
        .cdi_manuels_reference_for_actor(etab, adm, "admin")
        .await
        .unwrap()
        .notices
        .iter()
        .find(|n| n.libelle.contains(&marque))
        .unwrap()
        .id;
    ent.cdi_manuel_titre_ajouter_for_actor(
        etab,
        adm,
        "admin",
        NouveauTitreManuel {
            notice_id: notice,
            niveau: niveau.clone(),
            offre_id: None,
        },
    )
    .await
    .unwrap();

    assert!(matches!(
        ent.cdi_manuel_kits_preparer_for_actor(etab, parent, "parent", classe)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let k = ent
        .cdi_manuel_kits_preparer_for_actor(etab, adm, "admin", classe)
        .await
        .unwrap();
    assert_eq!((k.prepares, k.manquants), (1, 0));
    let d = ent
        .cdi_manuels_classe_for_actor(etab, adm, "admin", classe)
        .await
        .unwrap();
    assert_eq!(d.eleves[0].kit.len(), 1);
    assert_eq!(
        ent.cdi_manuel_kit_remettre_for_actor(etab, adm, "admin", eleve)
            .await
            .unwrap(),
        1
    );

    let jour = chrono::NaiveDate::from_ymd_opt(2031, 3, 12).unwrap(); // un mercredi hors vacances du labo
    ent.cdi_manuel_campagne_ouvrir_for_actor(
        etab,
        adm,
        "admin",
        NouvelleCampagneManuels {
            sorte: "retour".into(),
            libelle: format!("Retour {marque}"),
            passages: vec![NouveauPassageManuels {
                classe_id: classe,
                jour,
                heure: None,
                lieu: "CDI".into(),
            }],
        },
    )
    .await
    .unwrap();
    let c = ent
        .cdi_manuel_campagnes_for_actor(etab, adm, "admin")
        .await
        .unwrap();
    assert_eq!(
        c.iter()
            .find(|c| c.libelle.contains(&marque))
            .unwrap()
            .passages[0]
            .restants,
        1
    );

    ent.cdi_manuel_regler_for_actor(etab, adm, "admin", ReglageManuels { accuse_actif: true })
        .await
        .unwrap();
    assert_eq!(
        ent.cdi_manuel_accuses_demander_for_actor(etab, adm, "admin", classe)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.cdi_manuel_accuses_demander_for_actor(etab, adm, "admin", classe)
            .await
            .unwrap(),
        0,
        "même liste : pas redemandée"
    );
    let accuse = ent
        .cdi_manuel_accuses_for_actor(etab, adm, "admin")
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.eleve.contains(&marque))
        .unwrap();
    assert!(
        ent.cdi_manuel_accuser_for_user(etab, parent, accuse.id)
            .await
            .is_err(),
        "pas son enfant"
    );

    // Sans compte ni responsable : l'avis est proposé, à dire de vive voix, et rien ne part.
    let a = ent
        .cdi_avis_a_envoyer_au(etab, adm, "admin", jour)
        .await
        .unwrap();
    let mien = a
        .avis
        .iter()
        .find(|x| x.sorte == "manuel_a_rendre" && x.libelle.contains(&marque))
        .expect("avis proposé");
    assert_eq!(mien.destinataires, 0);
    assert_eq!(
        ent.cdi_avis_envoyer_au(
            etab,
            adm,
            "admin",
            EnvoyerAvisCdi {
                cles: vec![mien.cle.clone()]
            },
            jour
        )
        .await
        .unwrap(),
        0
    );
    let dimanche = chrono::NaiveDate::from_ymd_opt(2031, 3, 16).unwrap();
    assert!(ent
        .cdi_avis_envoyer_au(
            etab,
            adm,
            "admin",
            EnvoyerAvisCdi {
                cles: vec![mien.cle.clone()]
            },
            dimanche
        )
        .await
        .is_err());
}
