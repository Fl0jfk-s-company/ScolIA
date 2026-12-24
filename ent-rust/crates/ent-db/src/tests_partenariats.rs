//! Partenariats, contre la base locale (feature `labo`).

use chrono::{Duration, NaiveDate, Utc};
use ent_types::partenariats::*;
use uuid::Uuid;

use super::tests_inscriptions::labo;
use crate::eleve_confidentialite::PoserConfidentialite;

fn fiche() -> PartOffreBody {
    PartOffreBody {
        titre: "Stage d'anglais".into(),
        partenaire: "Association".into(),
        engagement: "Je m'engage à régler.".into(),
        signature_requise: true,
        questions: vec!["Régime alimentaire ?".into()],
        places_max: Some(2),
        inscription_en_ligne: true,
        catalogue_public: true,
        ..Default::default()
    }
}

#[tokio::test]
async fn offre_publication_creneaux_et_inscriptions_de_l_equipe() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.cpe.user_id, "cpe");
    let id = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    // Un brouillon n'est pas au catalogue.
    assert!(ent.part_publiques(etab).await.unwrap().iter().all(|o| o.id != id));
    ent.part_statut(etab, a, ar, id, "publie").await.unwrap();
    let publique = ent
        .part_publiques(etab)
        .await
        .unwrap()
        .into_iter()
        .find(|o| o.id == id)
        .expect("publiée");
    assert_eq!(publique.places_restantes, Some(2));

    let debut = Utc::now() + Duration::days(8);
    let creneau = ent
        .part_ajouter_date(
            etab,
            a,
            ar,
            id,
            &PartDateBody {
                nature: "creneau".into(),
                titre: "Groupe 1".into(),
                debut,
                fin: debut + Duration::hours(1),
                lieu: "Salle 3".into(),
                places: Some(1),
            },
        )
        .await
        .unwrap();
    let eleve = c.eleve_lea_id;
    let lot = PartLotBody {
        classes: vec![],
        eleves: vec![eleve],
    };
    assert_eq!(ent.part_inscrire_lot(etab, a, ar, id, &lot).await.unwrap(), 1);
    // Rejouer n'inscrit pas deux fois.
    assert_eq!(ent.part_inscrire_lot(etab, a, ar, id, &lot).await.unwrap(), 0);
    let inscription = ent.part_detail(etab, a, ar, id).await.unwrap().inscriptions[0].id;
    ent.part_decider(
        etab,
        a,
        ar,
        inscription,
        &PartDecisionBody {
            paiement: Some("regle".into()),
            creneau_id: Some(creneau),
            note: Some("=1+1".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let d = ent.part_detail(etab, a, ar, id).await.unwrap();
    assert_eq!(d.dates[0].pris, 1);
    assert_eq!(d.inscriptions[0].paiement, "regle");
    let csv = ent.part_export(etab, a, ar, id).await.unwrap();
    assert!(!csv.contains(";=1+1"), "pas de formule dans le tableur");

    // Annuler le créneau libère la place.
    ent.part_annuler_date(etab, a, ar, creneau).await.unwrap();
    let d = ent.part_detail(etab, a, ar, id).await.unwrap();
    assert_eq!(d.inscriptions[0].creneau_id, None);
    // Une offre avec inscriptions s'archive, elle ne s'efface pas ; ses questions ne changent plus.
    assert!(ent.part_supprimer(etab, a, ar, id).await.is_err());
    let mut autre = fiche();
    autre.questions = vec![];
    assert!(ent.part_modifier(etab, a, ar, id, &autre).await.is_err());

    // Ni un professeur ni un inconnu ne gèrent les offres ; un compte sans enfant n'inscrit personne.
    assert!(ent.part_liste(etab, Uuid::new_v4(), "prof").await.is_err());
    assert!(ent
        .part_inscrire_famille(
            etab,
            Uuid::new_v4(),
            "parent",
            id,
            &PartInscrireBody {
                eleve_id: eleve,
                contact_email: "x@exemple.test".into(),
                ..Default::default()
            },
        )
        .await
        .is_err());
}

#[tokio::test]
async fn un_eleve_protege_n_est_pas_nomme_a_un_tiers_dans_les_partenariats() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.cpe.user_id, "cpe");
    let id = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    let lot = PartLotBody {
        classes: vec![],
        eleves: vec![c.eleve_lea_id],
    };
    assert_eq!(ent.part_inscrire_lot(etab, a, ar, id, &lot).await.unwrap(), 1);
    let inscription = ent.part_detail(etab, a, ar, id).await.unwrap().inscriptions[0].id;
    ent.poser_confidentialite_a(
        "direction",
        PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: c.eleve_lea_id,
            motif: "Mesure de protection".into(),
            mesures: vec![],
            du: NaiveDate::from_ymd_opt(2026, 1, 1),
            au: None,
            acteur: c.direction.user_id,
        },
        Utc::now(),
    )
    .await
    .unwrap();

    let d = ent.part_detail(etab, a, ar, id).await.unwrap();
    assert!(d.masques == 1 && d.inscriptions.is_empty());
    assert!(ent
        .part_decider(etab, a, ar, inscription, &PartDecisionBody::default())
        .await
        .is_err());
    // Une autre offre : le lot ne l'inscrit pas.
    let autre = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    assert_eq!(ent.part_inscrire_lot(etab, a, ar, autre, &lot).await.unwrap(), 0);
}
