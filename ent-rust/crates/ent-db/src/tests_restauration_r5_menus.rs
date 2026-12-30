//! Socle 40, lot R5, deuxième tranche « menus versionnés » : tests contre la base locale (feature `labo`).

use super::*;
use crate::tests_evaluations::labo;
use chrono::{Duration, NaiveDate};
use domain_eleve::{
    Allergene, CategoriePlat, MotifModificationMenu, OptionMenu, PresenceAllergene,
};
use ent_auth::Role;
use uuid::Uuid;

/// Un lundi lointain, propre à chaque test (la base est partagée).
fn lundi(decalage_semaines: i64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2041, 3, 4).unwrap() + Duration::weeks(decalage_semaines)
}

async fn service(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_repas_activite (id, etablissement_id, code, libelle, kind) VALUES ($1, $2, $3, 'Menus R5', 'soir')")
        .bind(id)
        .bind(etab)
        .bind(format!("r5m-{id}"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

async fn plat(ent: &PgEnt, etab: Uuid, role: &str, nom: &str, veg: bool, complet: bool) -> Uuid {
    let id = ent
        .plat_creer_for_actor(
            etab,
            role,
            PlatSaisi {
                libelle: nom.to_string(),
                categorie: CategoriePlat::Plat,
                vegetarien: veg,
                origine_viande: None,
                de_saison: false,
            },
        )
        .await
        .unwrap();
    if complet {
        let tout: Vec<_> = Allergene::TOUS
            .iter()
            .map(|a| (*a, PresenceAllergene::Absent))
            .collect();
        ent.plat_allergenes_poser_for_actor(etab, role, id, &tout)
            .await
            .unwrap();
    }
    id
}

#[tokio::test]
async fn publication_bloquee_par_un_allergene_non_renseigne_puis_publiee_avec_avertissement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, role, user) = (
        cast.etablissement_id,
        Role::Direction.as_str(),
        cast.direction.user_id,
    );
    let act = service(&ent, etab).await;
    let jour = lundi(0);
    let poulet = plat(&ent, etab, role, "Poulet R5m", false, true).await;
    let flan = plat(&ent, etab, role, "Flan R5m", false, false).await;

    // Menu vide refusé ; menu avec plat inconnu refusé.
    assert!(matches!(
        ent.menu_brouillon_poser_for_actor(etab, role, act, jour, &[])
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        ent.menu_brouillon_poser_for_actor(
            etab,
            role,
            act,
            jour,
            &[LigneMenuSaisie {
                option: None,
                plat_id: Uuid::new_v4()
            }]
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    // Une famille ne compose pas le menu.
    assert!(matches!(
        ent.menu_brouillon_poser_for_actor(
            etab,
            Role::Parent.as_str(),
            act,
            jour,
            &[LigneMenuSaisie {
                option: None,
                plat_id: poulet
            }]
        )
        .await,
        Err(EntDbError::Forbidden)
    ));

    let l = |p| LigneMenuSaisie {
        option: None,
        plat_id: p,
    };
    let (menu, v) = ent
        .menu_brouillon_poser_for_actor(etab, role, act, jour, &[l(poulet), l(flan)])
        .await
        .unwrap();
    assert_eq!(v, 1);
    // Le flan n'a aucun allergène renseigné : blocage nommé (R-RS20).
    match ent
        .menu_publier_for_actor(etab, role, user, menu, None)
        .await
        .unwrap()
    {
        PublicationMenu::Bloque { vide, plats } => {
            assert!(!vide);
            assert_eq!(plats.len(), 1);
            assert_eq!(plats[0].0, "Flan R5m");
            assert_eq!(plats[0].1.len(), 14);
        }
        autre => panic!("{autre:?}"),
    }
    assert!(
        ent.menu_publie_lire(etab, act, jour)
            .await
            .unwrap()
            .is_none(),
        "rien de publié"
    );

    // On recompose le même brouillon (même version) sans le flan : publié, avec l'avertissement végétarien.
    let (menu2, v2) = ent
        .menu_brouillon_poser_for_actor(etab, role, act, jour, &[l(poulet)])
        .await
        .unwrap();
    assert_eq!((menu2, v2), (menu, 1));
    match ent
        .menu_publier_for_actor(etab, role, user, menu, None)
        .await
        .unwrap()
    {
        PublicationMenu::Publie {
            version,
            avertissements,
        } => {
            assert_eq!(version, 1);
            assert_eq!(
                avertissements,
                vec!["pas_de_choix_vegetarien_cette_semaine"]
            );
        }
        autre => panic!("{autre:?}"),
    }
    let vue = ent
        .menu_publie_lire(etab, act, jour)
        .await
        .unwrap()
        .expect("menu publié");
    assert_eq!(vue.version, 1);
    assert!(vue.modifie.is_none());
    assert_eq!(vue.lignes.len(), 1);
    assert_eq!(vue.lignes[0].plat, "Poulet R5m");
    assert!(
        vue.lignes[0].allergenes.is_empty(),
        "tout est absent : rien à afficher"
    );
}

#[tokio::test]
async fn modifier_un_menu_publie_cree_une_version_avec_motif_et_fige_l_ancienne() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, role, user) = (
        cast.etablissement_id,
        Role::Direction.as_str(),
        cast.direction.user_id,
    );
    let act = service(&ent, etab).await;
    let jour = lundi(1);
    let poisson = plat(&ent, etab, role, "Poisson R5m", false, true).await;
    let omelette = plat(&ent, etab, role, "Omelette R5m", true, true).await;
    let l = |o, p| LigneMenuSaisie {
        option: o,
        plat_id: p,
    };

    let (menu, _) = ent
        .menu_brouillon_poser_for_actor(etab, role, act, jour, &[l(None, poisson)])
        .await
        .unwrap();
    ent.menu_publier_for_actor(etab, role, user, menu, None)
        .await
        .unwrap();

    // Nouvelle version : sans motif refusée, avec motif acceptée ; l'option végétarienne lève l'avertissement.
    let (menu_b, v2) = ent
        .menu_brouillon_poser_for_actor(
            etab,
            role,
            act,
            jour,
            &[
                l(Some(OptionMenu::A), poisson),
                l(Some(OptionMenu::Vegetarien), omelette),
            ],
        )
        .await
        .unwrap();
    assert_eq!((menu_b, v2), (menu, 2));
    assert!(matches!(
        ent.menu_publier_for_actor(etab, role, user, menu, None)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    match ent
        .menu_publier_for_actor(etab, role, user, menu, Some(MotifModificationMenu::Rupture))
        .await
        .unwrap()
    {
        PublicationMenu::Publie {
            version,
            avertissements,
        } => {
            assert_eq!(version, 2);
            assert!(avertissements.is_empty());
        }
        autre => panic!("{autre:?}"),
    }
    let vue = ent
        .menu_publie_lire(etab, act, jour)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(vue.version, 2);
    assert_eq!(vue.modifie, Some("produit en rupture"));
    assert_eq!(
        vue.lignes.iter().map(|x| x.option).collect::<Vec<_>>(),
        vec![Some("a"), Some("vegetarien")]
    );

    // Registre : version 2 publiée, version 1 remplacée, aucune suppression.
    let reg = ent
        .menu_versions_lister_for_actor(etab, role, menu)
        .await
        .unwrap();
    assert_eq!(
        reg.iter()
            .map(|v| (v.version, v.etat.as_str()))
            .collect::<Vec<_>>(),
        vec![(2, "publie"), (1, "remplace")]
    );
    assert!(matches!(
        ent.menu_versions_lister_for_actor(etab, Role::Parent.as_str(), menu)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // La base fige la version publiée et refuse toute suppression.
    for sql in [
        "DELETE FROM ent_repas_menu_version WHERE menu_id = $1 AND etat <> 'brouillon'",
        "UPDATE ent_repas_menu_version SET etat = 'brouillon', publie_le = NULL WHERE menu_id = $1 AND etat = 'publie'",
        "UPDATE ent_repas_menu_version SET motif_modification = 'erreur' WHERE menu_id = $1 AND etat = 'publie'",
        "DELETE FROM ent_repas_menu_ligne WHERE menu_version_id IN (SELECT id FROM ent_repas_menu_version WHERE menu_id = $1 AND etat = 'publie')",
        "UPDATE ent_repas_menu_ligne SET rang = 9 WHERE menu_version_id IN (SELECT id FROM ent_repas_menu_version WHERE menu_id = $1 AND etat = 'remplace')",
    ] {
        let r = sqlx::query(sql).bind(menu).execute(ent.pool_verif()).await;
        assert!(r.is_err(), "{sql}");
    }
}

#[tokio::test]
async fn un_choix_vegetarien_un_autre_jour_de_la_semaine_leve_l_avertissement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, role, user) = (
        cast.etablissement_id,
        Role::Direction.as_str(),
        cast.direction.user_id,
    );
    let act = service(&ent, etab).await;
    let l = |p| LigneMenuSaisie {
        option: None,
        plat_id: p,
    };
    let lundi = lundi(2);
    let veg = plat(&ent, etab, role, "Gratin R5m", true, true).await;
    let viande = plat(&ent, etab, role, "Steak R5m", false, true).await;

    let (m1, _) = ent
        .menu_brouillon_poser_for_actor(etab, role, act, lundi, &[l(veg)])
        .await
        .unwrap();
    ent.menu_publier_for_actor(etab, role, user, m1, None)
        .await
        .unwrap();
    let (m2, _) = ent
        .menu_brouillon_poser_for_actor(etab, role, act, lundi + Duration::days(2), &[l(viande)])
        .await
        .unwrap();
    match ent
        .menu_publier_for_actor(etab, role, user, m2, None)
        .await
        .unwrap()
    {
        PublicationMenu::Publie { avertissements, .. } => assert!(avertissements.is_empty()),
        autre => panic!("{autre:?}"),
    }
    // La semaine suivante n'est pas couverte par le lundi publié.
    let (m3, _) = ent
        .menu_brouillon_poser_for_actor(etab, role, act, lundi + Duration::days(7), &[l(viande)])
        .await
        .unwrap();
    match ent
        .menu_publier_for_actor(etab, role, user, m3, None)
        .await
        .unwrap()
    {
        PublicationMenu::Publie { avertissements, .. } => assert_eq!(avertissements.len(), 1),
        autre => panic!("{autre:?}"),
    }
}

#[tokio::test]
async fn semaine_de_la_cuisine_et_report_au_menu_du_jour_pour_le_midi() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, role, user) = (
        cast.etablissement_id,
        Role::Direction.as_str(),
        cast.direction.user_id,
    );
    let act = service(&ent, etab).await;
    sqlx::query("UPDATE ent_repas_activite SET kind = 'midi' WHERE id = $1")
        .bind(act)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let jour = lundi(20);
    let gratin = plat(&ent, etab, role, "Gratin R5s", true, true).await;
    let (menu, _) = ent
        .menu_brouillon_poser_for_actor(
            etab,
            role,
            act,
            jour,
            &[LigneMenuSaisie {
                option: None,
                plat_id: gratin,
            }],
        )
        .await
        .unwrap();
    let semaine = ent
        .menus_semaine_for_actor(etab, role, act, jour)
        .await
        .unwrap();
    assert_eq!(semaine.len(), 1);
    assert_eq!(semaine[0].version_publiee, None);
    assert_eq!(semaine[0].brouillon.as_ref().map(Vec::len), Some(1));
    assert!(matches!(
        ent.menus_semaine_for_actor(etab, Role::Parent.as_str(), act, jour)
            .await,
        Err(EntDbError::Forbidden)
    ));

    ent.menu_publier_for_actor(etab, role, user, menu, None)
        .await
        .unwrap();
    ent.menu_reporter_au_menu_du_jour(etab, role, user, menu)
        .await
        .unwrap();
    let semaine = ent
        .menus_semaine_for_actor(etab, role, act, jour)
        .await
        .unwrap();
    assert_eq!(semaine[0].version_publiee, Some(1));
    assert_eq!(semaine[0].publiees[0].plat_id, gratin);
    assert_eq!(semaine[0].brouillon, None);
    // Les familles le lisent par la route historique du menu du jour.
    let du_jour = ent
        .list_menus_cantine_for_actor(etab, user, Role::Parent.as_str(), jour, jour)
        .await
        .unwrap();
    assert_eq!(du_jour.len(), 1);
    assert_eq!(du_jour[0].plat, "Gratin R5s");
    assert!(du_jour[0].publie);
}

#[tokio::test]
async fn un_menu_du_jour_publie_alerte_pour_les_assiettes_adaptees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, role) = (cast.etablissement_id, Role::Direction.as_str());
    let act = service(&ent, etab).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let poisson = plat(&ent, etab, role, "Poisson du jour", false, true).await;
    let (menu, _) = ent
        .menu_brouillon_poser_for_actor(
            etab,
            role,
            act,
            jour,
            &[LigneMenuSaisie {
                option: None,
                plat_id: poisson,
            }],
        )
        .await
        .unwrap();
    // Publié par un autre compte que la direction : celle-ci reçoit l'alerte.
    ent.menu_publier_for_actor(etab, role, cast.parent_lea.user_id, menu, None)
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'restauration_assiettes_adaptees'")
        .bind(etab).bind(cast.direction.user_id).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(n, 1);
}
