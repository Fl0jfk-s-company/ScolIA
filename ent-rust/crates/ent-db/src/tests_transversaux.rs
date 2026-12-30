//! Enseignements transversaux : droits, règles d'intervention, cycle proposer, demander des changements, valider.

use crate::tests_evaluations::{labo, monde};
use crate::EntDbError;
use ent_types::transversaux::*;

#[tokio::test]
async fn positionnement_propose_revu_puis_valide_et_droits_tenus() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir) = (m.etab, cast.prof.user_id, cast.direction.user_id);
    assert!(matches!(
        ent.installer_programme_transversal_for_actor(etab, "prof")
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.installer_programme_transversal_for_actor(etab, "direction")
        .await
        .unwrap();
    // Deux fois : rien en double.
    ent.installer_programme_transversal_for_actor(etab, "direction")
        .await
        .unwrap();
    let ecran = ent
        .transversaux_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    assert_eq!(ecran.domaines.len(), 2);
    assert_eq!(
        ecran.domaines[0].seances.len() + ecran.domaines[1].seances.len(),
        21
    );
    assert!(ecran.personnels.is_empty() && !ecran.administre);
    let classe = ecran
        .classes
        .iter()
        .find(|c| c.classe_id == m.classe)
        .expect("classe de l'année");
    let niveau = classe.niveau.clone().unwrap_or_else(|| "6e".into());
    let seances: Vec<&SeanceTrvDto> = ecran
        .domaines
        .iter()
        .flat_map(|d| &d.seances)
        .filter(|s| s.niveau == niveau)
        .collect();
    let libre = seances
        .iter()
        .find(|s| s.qui == "libre")
        .expect("séance libre")
        .id;
    let corps = PositionnerBody {
        seance_id: libre,
        classe_id: m.classe,
        intervenant_id: None,
        idee: String::new(),
        date_seance: None,
    };
    let id = ent
        .positionner_transversal_for_actor(etab, prof, "prof", &corps)
        .await
        .unwrap();
    assert!(
        ent.positionner_transversal_for_actor(etab, prof, "prof", &corps)
            .await
            .is_err(),
        "pas deux fois"
    );
    // Un professeur ne positionne pas un collègue et ne décide pas.
    let pour_autrui = PositionnerBody {
        intervenant_id: Some(dir),
        ..corps.clone()
    };
    assert!(matches!(
        ent.positionner_transversal_for_actor(etab, prof, "prof", &pour_autrui)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let valider = DecisionTrvBody {
        action: "valider".into(),
        commentaire: String::new(),
    };
    assert!(matches!(
        ent.decider_positionnement_transversal_for_actor(etab, prof, "prof", id, &valider)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Sans idée de séance, rien ne se valide ; un changement demandé exige un commentaire.
    assert!(ent
        .decider_positionnement_transversal_for_actor(etab, dir, "direction", id, &valider)
        .await
        .is_err());
    let demande = DecisionTrvBody {
        action: "a_modifier".into(),
        commentaire: String::new(),
    };
    assert!(ent
        .decider_positionnement_transversal_for_actor(etab, dir, "direction", id, &demande)
        .await
        .is_err());
    let idee = ModifierPositionnementBody {
        idee: "Débat en petits groupes".into(),
        date_seance: None,
    };
    ent.modifier_positionnement_transversal_for_actor(etab, prof, "prof", id, &idee)
        .await
        .unwrap();
    ent.decider_positionnement_transversal_for_actor(etab, dir, "direction", id, &valider)
        .await
        .unwrap();
    let autre = ModifierPositionnementBody {
        idee: "Autre chose".into(),
        date_seance: None,
    };
    assert!(
        ent.modifier_positionnement_transversal_for_actor(etab, prof, "prof", id, &autre)
            .await
            .is_err(),
        "validé : figé"
    );
    // Retrait : la place se libère.
    ent.retirer_positionnement_transversal_for_actor(etab, prof, "prof", id)
        .await
        .unwrap();
    ent.positionner_transversal_for_actor(etab, prof, "prof", &corps)
        .await
        .unwrap();
    // Un responsable nommé pilote son domaine et positionne d'office.
    let domaine = ecran
        .domaines
        .iter()
        .find(|d| d.seances.iter().any(|s| s.id == libre))
        .unwrap();
    let body = DomaineTrvBody {
        libelle: domaine.libelle.clone(),
        description: String::new(),
        responsables: vec![prof],
    };
    ent.enregistrer_domaine_transversal_for_actor(etab, "direction", Some(domaine.id), &body)
        .await
        .unwrap();
    ent.positionner_transversal_for_actor(etab, prof, "prof", &pour_autrui)
        .await
        .unwrap();
    let apres = ent
        .transversaux_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    let s = apres
        .domaines
        .iter()
        .flat_map(|d| &d.seances)
        .find(|s| s.id == libre)
        .unwrap();
    assert!(s
        .positionnements
        .iter()
        .any(|p| p.user_id == dir && p.etat == "valide"));
    assert!(matches!(
        ent.transversaux_for_actor(etab, prof, "parent").await,
        Err(EntDbError::Forbidden)
    ));
}
