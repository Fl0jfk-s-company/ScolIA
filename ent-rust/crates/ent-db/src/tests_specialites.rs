//! Découverte des spécialités : places, doublons, chevauchements, validation, droits de la famille.

use crate::tests_evaluations::{labo, monde};
use crate::EntDbError;
use ent_types::specialites::*;

const ADMIN: &str = "admin";

#[tokio::test]
async fn choix_sans_doublon_ni_chevauchement_places_comptees_et_validation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, parent) = (m.etab, cast.direction.user_id, cast.parent_lea.user_id);
    let lea = cast.eleve_lea_id;
    ent.referentiel_affecter_eleve_classe(ADMIN, etab, m.classe, lea, None)
        .await
        .unwrap();
    let body = CampagneSpeBody {
        titre: "Découverte".into(),
        description: String::new(),
        min_choix: 2,
        max_choix: 2,
        limite: None,
        etat: "brouillon".into(),
        classes: vec![m.classe],
    };
    assert!(matches!(
        ent.enregistrer_campagne_spe_for_actor(etab, "prof", None, &body)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let id = ent
        .enregistrer_campagne_spe_for_actor(etab, "direction", None, &body)
        .await
        .unwrap();
    let serie = |spe: &str, debut: &str, fin: &str, places: i16| CreneauxSpeBody {
        specialite: spe.into(),
        animateur_id: Some(cast.prof.user_id),
        animateur: String::new(),
        salle: "B12".into(),
        jour: "2031-01-15".parse().unwrap(),
        debut: debut.into(),
        fin: fin.into(),
        duree_min: None,
        places,
    };
    for s in [
        serie("Maths", "9h", "10h", 1),
        serie("Physique", "9:30", "10:30", 5),
        serie("Maths", "11h", "12h", 5),
        serie("NSI", "10h", "11h", 5),
    ] {
        ent.ajouter_creneaux_spe_for_actor(etab, "direction", id, &s)
            .await
            .unwrap();
    }
    // Brouillon : la famille ne voit rien.
    assert!(ent
        .specialites_for_actor(etab, parent, "parent")
        .await
        .unwrap()
        .campagnes
        .is_empty());
    let ouverte = CampagneSpeBody {
        etat: "ouverte".into(),
        ..body.clone()
    };
    ent.enregistrer_campagne_spe_for_actor(etab, "direction", Some(id), &ouverte)
        .await
        .unwrap();
    let ecran = ent
        .specialites_for_actor(etab, parent, "parent")
        .await
        .unwrap();
    let c = &ecran.campagnes[0];
    assert!(
        c.eleves.iter().all(|e| e.eleve_id != m.eleves[1]) && c.eleves.len() == 2,
        "seulement ses enfants (Léa et Hannah)"
    );
    assert!(
        c.creneaux.iter().all(|x| x.inscrits.is_empty()),
        "aucun nom d'un autre élève"
    );
    let cr = |spe: &str, debut: &str| {
        c.creneaux
            .iter()
            .find(|x| x.specialite == spe && x.debut == debut)
            .unwrap()
            .id
    };
    let choix = |creneau_id| ChoixSpeBody {
        eleve_id: lea,
        creneau_id,
    };
    ent.choisir_creneau_spe_for_actor(etab, parent, "parent", &choix(cr("Maths", "09:00")))
        .await
        .unwrap();
    // Chevauchement, puis même spécialité.
    assert!(ent
        .choisir_creneau_spe_for_actor(etab, parent, "parent", &choix(cr("Physique", "09:30")))
        .await
        .is_err());
    assert!(ent
        .choisir_creneau_spe_for_actor(etab, parent, "parent", &choix(cr("Maths", "11:00")))
        .await
        .is_err());
    // Une famille n'agit que pour ses enfants ; le créneau d'une place est plein.
    let autre = ChoixSpeBody {
        eleve_id: m.eleves[1],
        creneau_id: cr("Maths", "09:00"),
    };
    assert!(matches!(
        ent.choisir_creneau_spe_for_actor(etab, parent, "parent", &autre)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.choisir_creneau_spe_for_actor(etab, dir, "direction", &autre)
            .await
            .is_err(),
        "complet"
    );
    let valider = ValidationSpeBody {
        eleve_id: lea,
        valider: true,
    };
    assert!(
        ent.valider_choix_spe_for_actor(etab, parent, "parent", id, &valider)
            .await
            .is_err(),
        "minimum"
    );
    ent.choisir_creneau_spe_for_actor(etab, parent, "parent", &choix(cr("NSI", "10:00")))
        .await
        .unwrap();
    ent.valider_choix_spe_for_actor(etab, parent, "parent", id, &valider)
        .await
        .unwrap();
    assert!(
        ent.retirer_choix_spe_for_actor(etab, parent, "parent", &choix(cr("NSI", "10:00")))
            .await
            .is_err(),
        "validé"
    );
    // Le professeur voit les inscrits de ses créneaux.
    let vue = ent
        .specialites_for_actor(etab, cast.prof.user_id, "prof")
        .await
        .unwrap();
    assert!(vue.campagnes[0]
        .creneaux
        .iter()
        .any(|x| x.inscrits.len() == 1));
    assert!(vue.campagnes[0].eleves.is_empty());
    // Suppression d'un créneau occupé : confirmation, et la validation tombe.
    let maths = cr("Maths", "09:00");
    assert!(ent
        .supprimer_creneau_spe_for_actor(etab, dir, "direction", maths, false)
        .await
        .is_err());
    ent.supprimer_creneau_spe_for_actor(etab, dir, "direction", maths, true)
        .await
        .unwrap();
    let apres = ent
        .specialites_for_actor(etab, parent, "parent")
        .await
        .unwrap();
    let e = apres.campagnes[0]
        .eleves
        .iter()
        .find(|e| e.eleve_id == lea)
        .unwrap();
    assert!(!e.valide && e.choisis.len() == 1);
    // Élève protégé : un animateur qui ne le suit pas compte une place prise sans lire son nom.
    let ses = CreneauxSpeBody {
        animateur_id: Some(cast.cpe.user_id),
        ..serie("SES", "14h", "15h", 5)
    };
    ent.ajouter_creneaux_spe_for_actor(etab, "direction", id, &ses)
        .await
        .unwrap();
    let ecran = ent
        .specialites_for_actor(etab, parent, "parent")
        .await
        .unwrap();
    let ses = ecran.campagnes[0]
        .creneaux
        .iter()
        .find(|x| x.specialite == "SES")
        .unwrap()
        .id;
    ent.choisir_creneau_spe_for_actor(etab, parent, "parent", &choix(ses))
        .await
        .unwrap();
    ent.poser_confidentialite(
        "direction",
        crate::eleve_confidentialite::PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: lea,
            motif: "Mesure de protection".into(),
            mesures: vec![],
            du: None,
            au: None,
            acteur: dir,
        },
    )
    .await
    .unwrap();
    let cpe = ent
        .specialites_for_actor(etab, cast.cpe.user_id, "cpe")
        .await
        .unwrap();
    let c = cpe.campagnes[0]
        .creneaux
        .iter()
        .find(|x| x.id == ses)
        .unwrap();
    assert_eq!(
        (c.pris, c.inscrits.clone()),
        (1, vec!["1 élève(s) non affiché(s)".to_string()])
    );
    // Close : la famille ne change plus rien.
    let close = CampagneSpeBody {
        etat: "close".into(),
        ..body
    };
    ent.enregistrer_campagne_spe_for_actor(etab, "direction", Some(id), &close)
        .await
        .unwrap();
    assert!(ent
        .retirer_choix_spe_for_actor(etab, parent, "parent", &choix(cr("NSI", "10:00")))
        .await
        .is_err());
}
