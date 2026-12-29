//! Socle 19, lots AG7, AG9 et AG10 : essais de bout en bout contre la base de labo (feature `labo`).

use super::*;
use crate::tests_agenda_ag0::labo;
use ent_auth::Role;
use ent_types::agenda::NouvelEvenement;
use ent_types::agenda_reunion::{
    DelaiReunion, DemandeConvocation, NouvelleReunion, OrdreDuJour, SaisiePoint,
};
use uuid::Uuid;

#[tokio::test]
async fn ag10_abonnement_flux_puis_revocation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let a = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: Role::Direction.as_str(),
    };
    for x in ent.agenda_abonnements(&a).await.unwrap() {
        ent.agenda_abonnement_revoquer(&a, x.id).await.unwrap();
    }
    let cree = ent.agenda_abonnement_creer(&a).await.unwrap();
    let jeton = cree
        .chemin
        .rsplit('/')
        .next()
        .unwrap()
        .trim_end_matches(".ics")
        .to_string();
    ent.agenda_flux_par_jeton(&jeton).await.unwrap();
    // Le compte d'un autre ne révoque pas le mien.
    let autre = Acteur {
        user_id: cast.prof.user_id,
        role: Role::Prof.as_str(),
        etablissement_id: etab,
    };
    assert!(ent
        .agenda_abonnement_revoquer(&autre, cree.abonnement.id)
        .await
        .is_err());
    ent.agenda_abonnement_revoquer(&a, cree.abonnement.id)
        .await
        .unwrap();
    assert!(ent.agenda_flux_par_jeton(&jeton).await.is_err());
}

#[tokio::test]
async fn ag9_liste_du_jour_reservee_a_l_accueil() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let a = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: Role::Direction.as_str(),
    };
    ent.agenda_accueil_jour(&a, None).await.unwrap();
    let parent = Acteur {
        etablissement_id: etab,
        user_id: cast.parent_lea.user_id,
        role: Role::Parent.as_str(),
    };
    assert!(ent.agenda_accueil_jour(&parent, None).await.is_err());
}

#[tokio::test]
async fn ag7_reunion_creee_convoquee_et_fermee_aux_familles() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let role = Role::Direction.as_str();
    let n = NouvelleReunion {
        evenement: Some(NouvelEvenement {
            type_code: "reunion".into(),
            titre: "Essai L12".into(),
            description: None,
            jour: domain_eleve::horloge::jour_paris() + chrono::Duration::days(9),
            jour_fin: None,
            heure_debut: chrono::NaiveTime::from_hms_opt(17, 0, 0),
            heure_fin: chrono::NaiveTime::from_hms_opt(18, 0, 0),
            salle_id: None,
            lieu_texte: Some("Salle 1".into()),
            confidentialite: None,
            invites: vec![prof],
            coupon: None,
        }),
        evenement_id: None,
        type_reunion: "equipe".into(),
        secretaire_user_id: None,
    };
    assert!(ent
        .reunion_creer(etab, cast.parent_lea.user_id, "parent", n.clone())
        .await
        .is_err());
    let r = ent.reunion_creer(etab, dir, role, n).await.unwrap();
    let point = SaisiePoint {
        intitule: "Rentrée".into(),
        nature: "information".into(),
        rapporteur_user_id: None,
        duree_min: None,
    };
    let odj = OrdreDuJour {
        version: r.version,
        points: vec![point],
    };
    let r = ent
        .reunion_ordre_du_jour(etab, dir, role, r.id, odj)
        .await
        .unwrap();
    // La confirmation porte le nombre lu à l'écran : un nombre faux est refusé.
    let faux = DemandeConvocation {
        nb_destinataires: r.nb_destinataires + 1,
        urgence_motif: None,
    };
    assert!(ent
        .reunion_convoquer(etab, dir, role, r.id, faux)
        .await
        .is_err());
    let juste = DemandeConvocation {
        nb_destinataires: r.nb_destinataires,
        urgence_motif: None,
    };
    // R-AG10 : un délai réglé à 30 jours, avec urgence à 3, exige un motif pour une réunion dans 9 jours.
    ent.reunion_delai_regler(
        etab,
        dir,
        role,
        DelaiReunion {
            type_reunion: "equipe".into(),
            delai_jours: 30,
            urgence_jours: Some(3),
        },
    )
    .await
    .unwrap();
    assert!(ent
        .reunion_delai_regler(
            etab,
            prof,
            "prof",
            DelaiReunion {
                type_reunion: "equipe".into(),
                delai_jours: 0,
                urgence_jours: None,
            },
        )
        .await
        .is_err());
    assert!(ent
        .reunion_convoquer(etab, dir, role, r.id, juste.clone())
        .await
        .is_err());
    let juste = DemandeConvocation {
        urgence_motif: Some("Situation de la classe".into()),
        ..juste
    };
    let c = ent
        .reunion_convoquer(etab, dir, role, r.id, juste)
        .await
        .unwrap();
    assert!(c.convoquee_le.is_some());
    let delai = c.delai.clone().expect("délai réglé");
    assert!(!delai.respecte);
    assert_eq!(delai.urgence_motif.as_deref(), Some("Situation de la classe"));
    // Relance des sans réponse : une fois, pas deux le même jour.
    assert_eq!(c.sans_reponse, 1);
    ent.reunion_relancer(etab, dir, role, r.id).await.unwrap();
    assert!(ent.reunion_relancer(etab, dir, role, r.id).await.is_err());
    assert!(ent
        .reunion_lire(etab, cast.parent_lea.user_id, "parent", r.id)
        .await
        .is_err());
    assert!(ent.reunion_lire(etab, prof, "prof", r.id).await.is_ok());
    assert!(ent
        .reunion_lire(etab, prof, "prof", Uuid::new_v4())
        .await
        .is_err());
}
