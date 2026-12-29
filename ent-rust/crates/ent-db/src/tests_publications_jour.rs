//! Socle 17, compléments : reprise de l'ancien module (AN1c), affiche, informations du jour, droits des vues de
//! direction (feature `labo`).

use super::*;
use crate::tests_evaluations::labo;
use domain_eleve::CreerAnnonce;
use ent_auth::Role;

#[tokio::test]
async fn ancienne_annonce_reprise_et_retiree_des_deux_cotes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let rd = Role::Direction.as_str();
    let a = ent
        .publier_annonce_for_actor(
            rd,
            CreerAnnonce {
                etablissement_id: etab,
                titre: "Fermeture vendredi".into(),
                corps: "L'établissement ferme vendredi après-midi.".into(),
                audience: "tous".into(),
                cible_classe: None,
                actor_user_id: dir,
            },
        )
        .await
        .unwrap();
    let (pub_id, statut, dests): (uuid::Uuid, String, i64) = sqlx::query_as(
        "SELECT p.id, p.statut, (SELECT count(*) FROM ent_pub_destinataire d WHERE d.publication_id = p.id)
           FROM ent_pub_publication p WHERE p.etablissement_id = $1 AND p.annonce_id = $2",
    )
    .bind(etab)
    .bind(a.id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        (statut.as_str(), dests),
        ("publiee", 0),
        "miroir sans destinataire : jamais deux avis"
    );
    // La liste unique du personnel garde l'ancienne annonce.
    let fil = ent.pub_fil_complet_for_actor(etab, dir, rd).await.unwrap();
    assert!(fil.iter().any(|p| p.id == a.id));
    // Retrait depuis le nouveau module : l'ancienne annonce est retirée aussi.
    ent.pub_retirer_for_actor(etab, dir, rd, pub_id, "erreur de date")
        .await
        .unwrap();
    let (s,): (String,) = sqlx::query_as("SELECT statut FROM ent_annonce WHERE id = $1")
        .bind(a.id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(s, "retiree");
}

#[tokio::test]
async fn vues_de_direction_et_journee_de_l_enfant_refusent_les_autres() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (parent, rp) = (cast.parent_lea.user_id, Role::Parent.as_str());
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    assert!(ent
        .pub_tableau_budget_for_actor(etab, parent, rp)
        .await
        .is_err());
    assert!(ent
        .pub_personnels_sans_compte_for_actor(etab, parent, rp)
        .await
        .is_err());
    assert!(ent
        .pub_cibles_personnels_for_actor(etab, parent, rp)
        .await
        .is_err());
    ent.pub_tableau_budget_for_actor(etab, dir, rd)
        .await
        .unwrap();
    ent.pub_cibles_personnels_for_actor(etab, dir, rd)
        .await
        .unwrap();
    ent.pub_personnels_sans_compte_for_actor(etab, dir, rd)
        .await
        .unwrap();

    let siens = ent.mes_enfants_for_parent(etab, parent, rp).await.unwrap();
    let autre = ent
        .mes_enfants_for_parent(etab, cast.parent_tom.user_id, rp)
        .await
        .unwrap();
    ent.pub_informations_du_jour_for_actor(etab, parent, rp, Some(siens[0].eleve.id))
        .await
        .unwrap();
    let autre = autre
        .iter()
        .find(|a| siens.iter().all(|s| s.eleve.id != a.eleve.id))
        .map(|a| a.eleve.id);
    if let Some(autre) = autre {
        assert!(ent
            .pub_informations_du_jour_for_actor(etab, parent, rp, Some(autre))
            .await
            .is_err());
    }
    assert!(ent
        .pub_informations_du_jour_for_actor(etab, dir, rd, None)
        .await
        .is_err());
}
