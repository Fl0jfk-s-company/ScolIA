//! Socle 45 : étiquettes, cartes d'une classe, campagne de retour, reprise des prêts. Socle 44 : demande d'intervention
//! venue de l'internat. Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::cdi::*;
use crate::outbox::{ConfigDistribution, Publier};
use crate::tests_evaluations::labo;
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::cdi_campagne::*;
use uuid::Uuid;

#[tokio::test]
async fn cartes_etiquettes_reprise_et_campagne() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, parent) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
    );
    ent.cdi_categories_amorcer_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let marque = Uuid::new_v4().simple().to_string();
    let code_classe = format!("CR-{}", &marque[..8]);
    let (classe, eleve) = (Uuid::new_v4(), Uuid::new_v4());
    let pool = ent.pool_verif();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau)
                 SELECT $1, $2, id, $3, $3, $3 FROM ent_annee_scolaire WHERE etablissement_id = $2 AND courante")
        .bind(classe).bind(etab).bind(&code_classe).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, ine, status) VALUES ($1,$2,$3,'Yan',$4,'actif')")
        .bind(eleve).bind(etab).bind(&marque).bind(&marque[..11]).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
                 SELECT $1, $2, annee_id, $3, $4, ent_aujourdhui_etab($2) - 30 FROM ent_classe WHERE id = $4")
        .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(classe).execute(pool).await.unwrap();

    // Cartes de la classe : une par élève, pas deux fois sans le demander.
    let cartes = CartesClasseDto {
        classe_id: classe,
        categorie: "eleve_college".into(),
        remplacer: false,
    };
    assert!(matches!(
        ent.cdi_cartes_classe_for_actor(etab, parent, "parent", cartes.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(
        ent.cdi_cartes_classe_for_actor(etab, adm, "admin", cartes.clone())
            .await
            .unwrap()
            .nombre,
        1
    );
    assert!(ent
        .cdi_cartes_classe_for_actor(etab, adm, "admin", cartes.clone())
        .await
        .is_err());
    assert_eq!(
        ent.cdi_cartes_classe_for_actor(
            etab,
            adm,
            "admin",
            CartesClasseDto {
                remplacer: true,
                ..cartes
            }
        )
        .await
        .unwrap()
        .nombre,
        1
    );

    // Étiquettes d'un document.
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi {
                id: None,
                libelle: format!("Fonds {marque}"),
                site_id: None,
                salle_id: None,
                actif: true,
            },
        )
        .await
        .unwrap()
        .id;
    let csv = format!("titre;auteur;isbn;nature;nombre;cote\nRoman {marque};;;livre;2;R ROM\n");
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
    let (notice, code): (Uuid, String) = sqlx::query_as(
        "SELECT e.notice_id, e.code_barres FROM ent_exemplaire e JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
          WHERE e.etablissement_id = $1 AND n.titre = $2 ORDER BY e.code_barres LIMIT 1",
    )
    .bind(etab)
    .bind(format!("Roman {marque}"))
    .fetch_one(pool)
    .await
    .unwrap();
    let e = ent
        .cdi_etiquettes_for_actor(
            etab,
            adm,
            "admin",
            EtiquettesCdiDto {
                notice_id: Some(notice),
                depuis: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(e.nombre, 2);
    assert!(ent
        .cdi_etiquettes_for_actor(etab, adm, "admin", EtiquettesCdiDto::default())
        .await
        .is_err());

    // Reprise : l'aperçu n'écrit rien ; un inconnu est dit, jamais deviné.
    let csv = format!(
        "code_barres;nom;prenom;date_naissance;ine;date_pret;date_retour\n{code};{marque};Yan;;{};01/09/2025;15/09/2025\n{code};Inconnu;Jo;01/01/2010;;01/09/2025;15/09/2025\n",
        &marque[..11]
    );
    let import = ImportPretsDto {
        csv,
        categorie: "eleve_college".into(),
        apercu: true,
    };
    let r = ent
        .cdi_prets_importer_for_actor(etab, adm, "admin", import.clone())
        .await
        .unwrap();
    assert_eq!((r.prets, r.erreurs.len()), (1, 1), "{:?}", r.erreurs);
    let statut = |code: String| async move {
        sqlx::query_scalar::<_, String>(
            "SELECT statut FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2",
        )
        .bind(etab)
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    assert_eq!(statut(code.clone()).await, "disponible");
    let r = ent
        .cdi_prets_importer_for_actor(
            etab,
            adm,
            "admin",
            ImportPretsDto {
                apercu: false,
                ..import
            },
        )
        .await
        .unwrap();
    assert_eq!(r.prets, 1);
    assert_eq!(statut(code).await, "en_pret");

    // Campagne : des nombres par classe, aucun envoi à l'aperçu, élève sans compte signalé.
    let butoir = domain_eleve::horloge::jour_paris() + chrono::Duration::days(20);
    let b = ent
        .cdi_campagne_retour_for_actor(
            etab,
            adm,
            "admin",
            CampagneRetourDto {
                date_butoir: butoir,
                apercu: true,
            },
        )
        .await
        .unwrap();
    let ma_classe = b
        .classes
        .iter()
        .find(|c| c.classe == code_classe)
        .expect("classe au bilan");
    assert_eq!(
        (ma_classe.emprunteurs, ma_classe.documents, b.envoyes),
        (1, 1, 0)
    );
    assert!(b.sans_compte >= 1);
}

#[tokio::test]
async fn l_internat_ouvre_une_demande_d_intervention_une_seule_fois() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm) = (cast.etablissement_id, cast.admin.user_id);
    let evenement = Uuid::new_v4();
    let publier = || async {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool_verif(), etab)
            .await
            .unwrap();
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: crate::materiel_reactions::INTERVENTION_INTERNAT.into(),
            aggregate: AggregateKind::Internat,
            aggregate_id: evenement,
            eleve_id: None,
            payload: serde_json::json!({ "zone_id": null, "chambre_id": null }),
            actor_user_id: Some(adm.to_string()),
        })
        .await
        .unwrap();
        tx.commit().await.unwrap();
    };
    publier().await;
    publier().await;
    ent.distributeur(ConfigDistribution {
        etablissement: Some(etab),
        ..ConfigDistribution::default()
    })
    .distribuer_tout()
    .await
    .unwrap();
    let l: Vec<(String, String)> = sqlx::query_as("SELECT lieu_libelle, etat FROM ent_materiel_intervention WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(evenement)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        l,
        [(
            "Internat, lieu à préciser".to_string(),
            "ouverte".to_string()
        )]
    );
}
