//! Socle 43, PS5, PS9 et PS10 : transport adapté, dernier car, export, covoiturage, convention et suivi partenaire.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::tests_periscolaire_suites::parent_de;
use super::*;
use chrono::{Duration, NaiveDate, NaiveTime};
use ent_types::partenariats::PartOffreBody;
use ent_types::periscolaire::*;
use ent_types::periscolaire_services::*;
use uuid::Uuid;

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn cadre() -> Option<(PgEnt, Uuid, NaiveDate, Uuid)> {
    let ent = connecter().await?;
    let etab = Uuid::new_v4();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let email = format!("p43v-{}@ent.local", Uuid::new_v4().simple());
    let direction = ent
        .register_user(
            &email,
            "MotDePasse-P43-Aa9!",
            Some("Direction"),
            etab,
            "direction",
        )
        .await
        .expect("compte")
        .id;
    Some((ent, etab, jour, direction))
}

async fn eleve(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1,$2,'Nom','Prenom','actif', now(), now())")
        .bind(id).bind(etab).execute(ent.pool_verif()).await.unwrap();
    id
}

fn annonce(zone: &str, consentement: bool) -> AnnonceCovoitBody {
    AnnonceCovoitBody {
        role: "cherche".into(),
        sens: "aller_retour".into(),
        jours: vec![1, 2],
        zone: zone.into(),
        places: 1,
        consentement,
    }
}

#[tokio::test]
async fn covoiturage_consentement_reciprocite_et_accord() {
    let Some((ent, etab, _, _)) = cadre().await else {
        return;
    };
    let (e1, e2) = (eleve(&ent, etab).await, eleve(&ent, etab).await);
    let (a, b) = (
        parent_de(&ent, etab, e1).await,
        parent_de(&ent, etab, e2).await,
    );
    assert!(ent
        .publier_annonce_covoit_for_actor(etab, a, &annonce("Les Vignes", false))
        .await
        .is_err());
    assert!(ent
        .publier_annonce_covoit_for_actor(etab, a, &annonce("3 rue Haute", true))
        .await
        .is_err());
    ent.publier_annonce_covoit_for_actor(etab, a, &annonce("Les Vignes", true))
        .await
        .unwrap();
    // Sans annonce, b ne voit rien.
    assert!(ent
        .covoiturage_for_actor(etab, b)
        .await
        .unwrap()
        .annonces
        .is_empty());
    ent.publier_annonce_covoit_for_actor(etab, b, &annonce("Le Port", true))
        .await
        .unwrap();
    let vue = ent.covoiturage_for_actor(etab, b).await.unwrap();
    assert_eq!(vue.annonces.len(), 1);
    ent.demander_contact_covoit_for_actor(etab, b, vue.annonces[0].id)
        .await
        .unwrap();
    let recue = ent.covoiturage_for_actor(etab, a).await.unwrap().contacts;
    assert!(recue[0].recue && recue[0].nom.is_none() && recue[0].courriel.is_none());
    // Le demandeur ne répond pas à sa propre demande.
    let oui = ReponseContactBody { accepter: true };
    assert!(ent
        .repondre_contact_covoit_for_actor(etab, b, recue[0].id, &oui)
        .await
        .is_err());
    ent.repondre_contact_covoit_for_actor(etab, a, recue[0].id, &oui)
        .await
        .unwrap();
    assert!(
        ent.covoiturage_for_actor(etab, b).await.unwrap().contacts[0]
            .courriel
            .is_some()
    );
    ent.retirer_annonce_covoit_for_actor(etab, a).await.unwrap();
    assert!(ent
        .covoiturage_for_actor(etab, b)
        .await
        .unwrap()
        .contacts
        .is_empty());
}

#[tokio::test]
async fn dernier_car_previent_une_seule_fois_et_exporte() {
    let Some((ent, etab, jour, dir)) = cadre().await else {
        return;
    };
    let e = eleve(&ent, etab).await;
    let parent = parent_de(&ent, etab, e).await;
    let heure = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap();
    let ligne = ent
        .creer_ligne_for_actor(
            etab,
            dir,
            "direction",
            &CreerLigneBody {
                code: "l1".into(),
                libelle: "Ligne 1".into(),
                organisateur: "region".into(),
                arrets: vec![
                    ArretBody {
                        ordre: 1,
                        libelle: "Mairie".into(),
                        heure_matin: Some(heure(7)),
                        heure_soir: None,
                    },
                    ArretBody {
                        ordre: 2,
                        libelle: "École".into(),
                        heure_matin: None,
                        heure_soir: Some(heure(17)),
                    },
                ],
            },
        )
        .await
        .unwrap();
    ent.abonner_for_actor(
        etab,
        dir,
        "direction",
        ligne.id,
        &AbonnerBody {
            eleve_id: e,
            arret_montee_id: ligne.arrets[0].id,
            arret_descente_id: ligne.arrets[1].id,
            jours: Some(vec![1, 2, 3, 4, 5, 6, 7]),
            du: jour,
            au: None,
        },
    )
    .await
    .unwrap();
    assert!(ent
        .dernier_car_for_actor(etab, dir, "direction", None)
        .await
        .unwrap()
        .is_empty());
    let a = ent
        .creer_activite_for_actor(
            etab,
            dir,
            "direction",
            &CreerActiviteBody {
                code: "tard".into(),
                libelle: "Atelier".into(),
                nature: "atelier".into(),
                site_id: None,
                responsable_agent_id: None,
                places: None,
                jours: vec![1, 2, 3, 4, 5, 6, 7],
                heure_debut: heure(17),
                heure_fin: heure(18),
                du: jour,
                au: jour + Duration::days(7),
                tarif_centimes: None,
            },
        )
        .await
        .unwrap();
    ent.changer_etat_activite_for_actor(etab, dir, "direction", a.id, "ouverte")
        .await
        .unwrap();
    ent.inscrire_for_actor(
        etab,
        dir,
        "direction",
        a.id,
        &InscrireBody {
            eleve_id: e,
            autorisee_le: Some(jour),
            autorisation_source: Some("secretariat".into()),
        },
    )
    .await
    .unwrap();
    ent.generer_seances_for_actor(
        etab,
        dir,
        "direction",
        a.id,
        &GenererSeancesBody { du: jour, au: jour },
    )
    .await
    .unwrap();
    let l = ent
        .dernier_car_for_actor(etab, dir, "direction", None)
        .await
        .unwrap();
    assert_eq!(
        (l.len(), l[0].source.as_str(), l[0].famille_prevenue),
        (1, "activite", false)
    );
    let b = PrevenirDernierCarBody {
        jour,
        eleve_ids: vec![e],
    };
    assert_eq!(
        ent.prevenir_dernier_car_for_actor(etab, dir, "direction", &b)
            .await
            .unwrap()
            .familles_prevenues,
        1
    );
    assert_eq!(
        ent.prevenir_dernier_car_for_actor(etab, dir, "direction", &b)
            .await
            .unwrap()
            .eleves,
        0
    );
    let csv = ent
        .export_autorite_transport_for_actor(etab, dir, "direction", "region")
        .await
        .unwrap();
    assert!(csv.contains("Ligne 1") && csv.contains("Mairie"));
    assert!(ent
        .export_autorite_transport_for_actor(etab, parent, "parent", "region")
        .await
        .is_err());
    assert!(ent
        .infos_service_famille_for_actor(etab, parent)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn le_partenaire_ne_voit_que_des_nombres_sous_convention() {
    let Some((ent, etab, jour, dir)) = cadre().await else {
        return;
    };
    let offre = ent
        .part_creer(
            etab,
            dir,
            "direction",
            &PartOffreBody {
                titre: "Escrime".into(),
                partenaire: "Cercle".into(),
                inscription_en_ligne: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(ent
        .part_acces_creer(etab, dir, "direction", offre)
        .await
        .is_err());
    let mut conv = ConventionBody {
        reference: "C-1".into(),
        signataire: "Président".into(),
        du: jour - Duration::days(1),
        au: jour + Duration::days(200),
        signee_le: Some(jour),
        assurance_au: None,
    };
    ent.part_convention_enregistrer(etab, dir, "direction", offre, &conv)
        .await
        .unwrap();
    let acces = ent
        .part_acces_creer(etab, dir, "direction", offre)
        .await
        .unwrap();
    assert_eq!(acces.expire_le, jour + Duration::days(90));
    let s = ent.part_suivi_partenaire(etab, &acces.code).await.unwrap();
    assert_eq!((s.titre.as_str(), s.validees), ("Escrime", 0));
    assert!(ent
        .part_suivi_partenaire(Uuid::new_v4(), &acces.code)
        .await
        .is_err());
    // Convention non signée : l'accès se ferme.
    conv.signee_le = None;
    ent.part_convention_enregistrer(etab, dir, "direction", offre, &conv)
        .await
        .unwrap();
    assert!(ent.part_suivi_partenaire(etab, &acces.code).await.is_err());
}
