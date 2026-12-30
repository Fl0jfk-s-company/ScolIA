//! Socle 40, lot R5 (menus), première tranche « plats et allergènes » : tests contre la base locale (feature `labo`).
//! Sans `ENT_DATABASE_URL`, scénarios ignorés. R-RS20 : un plat « non renseigné » n'est pas publiable.

use super::*;
use crate::tests_evaluations::labo;
use domain_eleve::{Allergene, CategoriePlat, LabelPlat, PresenceAllergene};
use ent_auth::Role;
use uuid::Uuid;

fn saisi(libelle: &str) -> PlatSaisi {
    PlatSaisi {
        libelle: libelle.to_string(),
        categorie: CategoriePlat::Plat,
        vegetarien: false,
        origine_viande: Some("France".to_string()),
        de_saison: true,
    }
}

#[tokio::test]
async fn un_plat_neuf_porte_les_quatorze_allergenes_non_renseignes_et_bloque_la_publication() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, role) = (cast.etablissement_id, Role::Direction.as_str());
    let id = ent
        .plat_creer_for_actor(etab, role, saisi("  Gratin dauphinois R5  "))
        .await
        .unwrap();

    let plats = ent.plats_lister_for_actor(etab, role, true).await.unwrap();
    let p = plats.iter().find(|p| p.id == id).expect("plat créé");
    assert_eq!(p.libelle, "Gratin dauphinois R5");
    assert_eq!(p.allergenes.len(), 14);
    assert!(p
        .allergenes
        .iter()
        .all(|(_, pres)| *pres == "non_renseigne"));
    assert_eq!(p.manquants.len(), 14);
    let bloquants = ent.plats_non_publiables_lister(etab, &[id]).await.unwrap();
    assert_eq!(bloquants.len(), 1);
    assert_eq!(bloquants[0].2.len(), 14);

    // Tout renseigné sauf le sésame : un seul manquant, nommé.
    let mut tout: Vec<_> = Allergene::TOUS
        .iter()
        .map(|a| (*a, PresenceAllergene::Absent))
        .collect();
    tout.retain(|(a, _)| *a != Allergene::Sesame);
    tout.push((Allergene::Lait, PresenceAllergene::Present));
    ent.plat_allergenes_poser_for_actor(etab, role, id, &tout)
        .await
        .unwrap();
    let bloquants = ent.plats_non_publiables_lister(etab, &[id]).await.unwrap();
    assert_eq!(bloquants[0].2, vec!["sesame"]);

    // Les 14 renseignés : publiable.
    ent.plat_allergenes_poser_for_actor(
        etab,
        role,
        id,
        &[(Allergene::Sesame, PresenceAllergene::Traces)],
    )
    .await
    .unwrap();
    assert!(ent
        .plats_non_publiables_lister(etab, &[id])
        .await
        .unwrap()
        .is_empty());
    let p = ent
        .plats_lister_for_actor(etab, role, true)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    assert!(
        p.allergenes.contains(&("lait", "present")) && p.allergenes.contains(&("sesame", "traces"))
    );
    assert!(p.manquants.is_empty());

    // Un plat inconnu de l'établissement ne se publie pas.
    let inconnu = Uuid::new_v4();
    let bloquants = ent
        .plats_non_publiables_lister(etab, &[id, inconnu])
        .await
        .unwrap();
    assert_eq!(bloquants.len(), 1);
    assert_eq!(bloquants[0].0, inconnu);
}

#[tokio::test]
async fn labels_modification_droits_et_valeurs_refusees() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, role) = (cast.etablissement_id, Role::Direction.as_str());
    let id = ent
        .plat_creer_for_actor(etab, role, saisi("Poulet rôti R5"))
        .await
        .unwrap();

    ent.plat_labels_poser_for_actor(
        etab,
        role,
        id,
        &[LabelPlat::Bio, LabelPlat::FaitMaison, LabelPlat::Bio],
    )
    .await
    .unwrap();
    let p = ent
        .plats_lister_for_actor(etab, role, true)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    assert_eq!(
        p.labels,
        vec!["bio", "fait_maison"],
        "sans doublon, dans l'ordre des labels"
    );
    ent.plat_labels_poser_for_actor(etab, role, id, &[])
        .await
        .unwrap();
    let p = ent
        .plats_lister_for_actor(etab, role, true)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    assert!(p.labels.is_empty());

    // Modification, puis retrait du catalogue : le plat n'apparaît plus dans les plats actifs.
    let mut v = saisi("Poulet rôti R5 (végétarien)");
    v.vegetarien = true;
    v.origine_viande = None;
    ent.plat_modifier_for_actor(etab, role, id, v, false)
        .await
        .unwrap();
    assert!(ent
        .plats_lister_for_actor(etab, role, true)
        .await
        .unwrap()
        .iter()
        .all(|p| p.id != id));
    let p = ent
        .plats_lister_for_actor(etab, role, false)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    assert!(p.vegetarien && p.origine_viande.is_none() && !p.actif);

    // Droits et valeurs : une famille ne gère pas le catalogue ; libellé vide, plat inconnu refusés.
    let parent = Role::Parent.as_str();
    assert!(matches!(
        ent.plat_creer_for_actor(etab, parent, saisi("X")).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.plats_lister_for_actor(etab, parent, true).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.plat_creer_for_actor(etab, role, saisi("   ")).await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(ent
        .plat_modifier_for_actor(etab, role, Uuid::new_v4(), saisi("Y"), true)
        .await
        .is_err());
    assert!(ent
        .plat_allergenes_poser_for_actor(etab, role, Uuid::new_v4(), &[])
        .await
        .is_err());
    // La base elle-même refuse un allergène hors des 14 et une présence hors catalogue.
    let r = sqlx::query(
        "UPDATE ent_repas_plat_allergene SET presence = 'peut-etre' WHERE plat_id = $1",
    )
    .bind(id)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err());
    let r = sqlx::query(
        "INSERT INTO ent_repas_plat_allergene (etablissement_id, plat_id, allergene_code) VALUES ($1, $2, 'chocolat')",
    )
    .bind(etab)
    .bind(id)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err());
}
