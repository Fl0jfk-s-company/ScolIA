//! Socle 44, lot RM8 (migration 7490). Contre la base locale de test (feature `labo`).

use crate::materiel_rentree::{regles, MODELES};
use crate::tests_voyages_v0d::cadre;
use ent_auth::Role;
use ent_types::materiel_rentree::*;

#[test]
fn quantites() {
    assert_eq!(regles::total("eleve", 1, 100, 5), 105);
    assert_eq!(regles::total("eleve", 2, 3, 5), 7);
    assert_eq!(regles::total("fixe", 4, 100, 5), 4);
    assert_eq!(regles::a_commander(10, 4), 6);
    assert_eq!(regles::a_commander(4, 10), 0);
}

#[tokio::test]
async fn besoins_et_taches_de_rentree() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let annee = c
        .ent
        .referentiel_annee_courante_assuree(c.etab)
        .await
        .unwrap();

    assert!(c.ent.rentree_tableau(&prof, None).await.is_err());
    let saisie = RentreeBesoinSaisieDto {
        annee_id: annee.id,
        libelle: "Calculatrice".into(),
        categorie: "autre".into(),
        niveau: None,
        base: "eleve".into(),
        quantite: 1,
        effectif_prevu: Some(40),
        stock_saisi: Some(10),
    };
    assert!(c
        .ent
        .rentree_besoin_creer(&prof, saisie.clone())
        .await
        .is_err());
    c.ent.rentree_besoin_creer(&dir, saisie).await.unwrap();
    let t = c.ent.rentree_tableau(&dir, Some(annee.id)).await.unwrap();
    let b = &t.besoins[0];
    assert_eq!(
        (b.total, b.stock, b.a_commander, b.effectif_source.as_str()),
        (42, 10, 32, "saisi")
    );
    let modif = RentreeBesoinModifDto {
        version: b.version + 1,
        quantite: 1,
        effectif_prevu: None,
        stock_saisi: None,
        actif: false,
    };
    assert!(c
        .ent
        .rentree_besoin_modifier(&dir, b.id, modif)
        .await
        .is_err());

    assert_eq!(
        c.ent.rentree_preparer(&dir, annee.id).await.unwrap(),
        MODELES.len()
    );
    assert_eq!(c.ent.rentree_preparer(&dir, annee.id).await.unwrap(), 0);
    let t = c.ent.rentree_tableau(&dir, Some(annee.id)).await.unwrap();
    c.ent
        .rentree_tache_fait(&dir, t.taches[0].id, true)
        .await
        .unwrap();
    let t2 = c.ent.rentree_tableau(&dir, Some(annee.id)).await.unwrap();
    assert_eq!(t2.taches.iter().filter(|x| x.etat == "faite").count(), 1);
    // Rappels : rejouables.
    let jour = t2.taches[1].echeance;
    assert!(c.ent.rentree_rappels_a(c.etab, jour).await.unwrap() >= 1);
    c.ent.rentree_rappels_a(c.etab, jour).await.unwrap();
}
