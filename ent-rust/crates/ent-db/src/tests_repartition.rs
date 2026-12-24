//! Répartition : droits de chacun, calcul avec séparation, placement à la main, publication au registre.

use crate::tests_evaluations::{labo, monde};
use crate::EntDbError;
use ent_types::repartition::*;

const ADMIN: &str = "admin";

#[tokio::test]
async fn avis_calcul_placement_et_publication() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let mut arrivees = Vec::new();
    for x in ["A", "B"] {
        let code = format!("R{x}-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
        let c = ent
            .referentiel_creer_classe(ADMIN, etab, Some(annee.id), &code, Some("3e"), Some("3EME"))
            .await
            .unwrap();
        arrivees.push(c.id);
    }
    let body = CampagneRepBody {
        libelle: "4e vers 3e".into(),
        etat: "saisie".into(),
        ouverte_familles: false,
        origines: vec![m.classe],
        arrivees: arrivees.clone(),
        capacite: 30,
    };
    assert!(matches!(
        ent.enregistrer_repartition_for_actor(etab, "prof", None, &body).await,
        Err(EntDbError::Forbidden)
    ));
    let id = ent.enregistrer_repartition_for_actor(etab, "direction", None, &body).await.unwrap();
    let (a, b) = (m.eleves[0], m.eleves[1]);
    let avis = AvisRepBody { niveau: Some(4), separer: vec![b] };
    // Le professeur principal renseigne sa classe ; un autre professeur non.
    ent.avis_repartition_for_actor(etab, prof, "prof", id, a, &avis).await.unwrap();
    assert!(matches!(
        ent.avis_repartition_for_actor(etab, m.autre_prof, "prof", id, a, &avis).await,
        Err(EntDbError::Forbidden)
    ));
    let vue = ent.repartitions_for_actor(etab, prof, "prof").await.unwrap();
    assert_eq!(vue.campagnes[0].eleves.len(), 3);
    assert!(vue.campagnes[0].bilan.is_empty() && vue.classes.is_empty());
    assert!(ent.publier_repartition_for_actor(etab, dir, "direction", id, true).await.is_err(), "pas de classe");
    ent.calculer_repartition_for_actor(etab, "direction", id).await.unwrap();
    let classe_de = |ecran: &EcranRepDto, e| {
        ecran.campagnes[0].eleves.iter().find(|x| x.eleve_id == e).and_then(|x| x.classe_id)
    };
    let apres = ent.repartitions_for_actor(etab, dir, "direction").await.unwrap();
    assert_ne!(classe_de(&apres, a), classe_de(&apres, b));
    assert!(apres.campagnes[0].alertes.is_empty());
    // Placé à la main : le calcul le laisse, et signale ce qui n'est plus respecté.
    let force = classe_de(&apres, b);
    ent.placer_repartition_for_actor(etab, "direction", id, a, force).await.unwrap();
    ent.placer_repartition_for_actor(etab, "direction", id, b, force).await.unwrap();
    ent.calculer_repartition_for_actor(etab, "direction", id).await.unwrap();
    let fige = ent.repartitions_for_actor(etab, dir, "direction").await.unwrap();
    assert_eq!(classe_de(&fige, a), force);
    assert_eq!(fige.campagnes[0].alertes.len(), 1);
    assert!(ent.publier_repartition_for_actor(etab, dir, "direction", id, false).await.is_err());
    assert_eq!(ent.publier_repartition_for_actor(etab, dir, "direction", id, true).await.unwrap(), 3);
    let publie = ent.repartitions_for_actor(etab, dir, "direction").await.unwrap();
    assert_eq!(publie.campagnes[0].etat, "publiee");
    assert!(ent.calculer_repartition_for_actor(etab, "direction", id).await.is_err());
}
