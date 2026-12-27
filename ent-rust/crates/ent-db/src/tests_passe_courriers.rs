//! Passe de sécurité du 25 décembre 2026 : courriers, notification d'absence, invitations, partenariats.

use chrono::{Duration, NaiveDate, Utc};
use ent_courriers::modele;
use ent_types::invitations::*;
use ent_types::partenariats::*;
use uuid::Uuid;

use crate::courriers::CibleCourrier;
use crate::eleve_confidentialite::PoserConfidentialite;
use crate::tests_inscriptions::{adm, labo};
use crate::tests_periscolaire_suites::parent_de;
use crate::{Acteur, PgEnt};

/// R-A18 : un agent lui-même parent de l'élève ne lit pas l'adresse de l'autre parent dans un courrier.
#[tokio::test]
async fn l_agent_en_conflit_ne_lit_pas_l_adresse_de_l_autre_parent() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea, dir) = (c.etablissement_id, c.eleve_lea_id, c.direction.user_id);
    let autre = parent_de(&ent, etab, lea).await;
    sqlx::query("UPDATE ent_personne SET adresse = '9 rue Introuvable' WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(autre)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let cible = CibleCourrier {
        eleve_id: Some(lea),
        ..CibleCourrier::default()
    };
    let m = modele("fiche_signalement_absenteisme").unwrap();
    let avant = ent
        .courrier_preparer_for_actor(etab, dir, "direction", m, &cible)
        .await
        .unwrap();
    assert!(
        format!("{avant:?}").contains("Introuvable"),
        "témoin : sans conflit, l'adresse est là"
    );

    let deja: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(etab)
    .bind(dir)
    .fetch_optional(ent.pool_verif())
    .await
    .unwrap();
    let personne = deja.unwrap_or_else(Uuid::new_v4);
    if deja.is_none() {
        sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, user_id, source) VALUES ($1,$2,'Agent',$3,'saisie')")
            .bind(personne)
            .bind(etab)
            .bind(dir)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id, lien, autorite_parentale) VALUES ($1,$2,$3,$4,$5,'parent',true)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lea)
        .bind(dir)
        .bind(personne)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let apres = ent
        .courrier_preparer_for_actor(etab, dir, "direction", m, &cible)
        .await
        .unwrap();
    assert!(!format!("{apres:?}").contains("Introuvable"), "{apres:?}");
}

/// Le motif écrit par la famille ne part ni dans la notification poussée ni dans un relevé remis à un parent.
#[tokio::test]
async fn le_motif_de_la_famille_ne_sort_ni_en_push_ni_dans_le_releve() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea) = (c.etablissement_id, c.eleve_lea_id);
    ent.register_push_device_sans_session(
        etab,
        c.cpe.user_id,
        "android",
        &format!("tok-{}", Uuid::new_v4()),
        None,
    )
    .await
    .unwrap();
    let motif: String =
        sqlx::query_scalar("SELECT code FROM ent_absence_motif ORDER BY code LIMIT 1")
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let absence = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif, statut) VALUES ($1,$2,$3,'2026-11-03','2026-11-03',$4,'a_traiter')")
        .bind(absence)
        .bind(etab)
        .bind(lea)
        .bind(&motif)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.justifier_absence_for_actor(
        etab,
        c.parent_lea.user_id,
        "parent",
        absence,
        "Secret de famille".into(),
    )
    .await
    .unwrap();
    let corps: Vec<String> = sqlx::query_scalar(
        "SELECT body FROM ent_push_outbox WHERE etablissement_id = $1 AND source_id = $2",
    )
    .bind(etab)
    .bind(absence)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        !corps.is_empty() && corps.iter().all(|b| !b.contains("Secret")),
        "{corps:?}"
    );

    let cible = CibleCourrier {
        eleve_id: Some(lea),
        du: NaiveDate::from_ymd_opt(2026, 11, 1),
        au: NaiveDate::from_ymd_opt(2026, 11, 30),
        ..CibleCourrier::default()
    };
    let releve = ent
        .courrier_preparer_for_actor(
            etab,
            c.direction.user_id,
            "direction",
            modele("releve_absences").unwrap(),
            &cible,
        )
        .await
        .unwrap();
    assert!(!releve.tables["absences"].is_empty());
    assert!(!format!("{releve:?}").contains("Secret"), "{releve:?}");
}

/// « Documents » ouverte mais « vie scolaire » fermée : pas de courrier d'absence pour ce responsable.
#[tokio::test]
async fn le_courrier_de_vie_scolaire_exige_la_rubrique() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea) = (c.etablissement_id, c.eleve_lea_id);
    let personne: Uuid = sqlx::query_scalar(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(lea)
    .bind(c.parent_lea.user_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let a = Acteur {
        etablissement_id: etab,
        user_id: c.direction.user_id,
        role: "direction",
    };
    let m = modele("avis_absence").unwrap();
    let avant = ent.courrier_destinataires_depot(&a, m, lea).await.unwrap();
    assert!(
        avant.iter().any(|d| d.personne_id == Some(personne)),
        "témoin"
    );
    sqlx::query("UPDATE ent_eleve_lien SET peut_voir_vs = false WHERE etablissement_id = $1 AND eleve_id = $2 AND personne_id = $3")
        .bind(etab)
        .bind(lea)
        .bind(personne)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let apres = ent.courrier_destinataires_depot(&a, m, lea).await.unwrap();
    assert!(apres.iter().all(|d| d.personne_id != Some(personne)));
}

fn evenement(liste_obligatoire: bool) -> InvEvenementBody {
    let debut = Utc::now() + Duration::days(20);
    InvEvenementBody {
        titre: "Remise des diplômes".into(),
        introduction: "Venez.".into(),
        theme: "remise_diplome".into(),
        lieu: "Gymnase".into(),
        debut,
        fin: debut + Duration::hours(2),
        cloture_le: None,
        places_max: None,
        personnes_max: 4,
        liste_obligatoire,
        destinataires: vec![],
        conservation_mois: 6,
    }
}

fn reponse(prenom: &str, nom: &str, personnes: i32) -> InvRepondreBody {
    InvRepondreBody {
        jeton: None,
        prenom: prenom.into(),
        nom: nom.into(),
        email: format!("famille-{}@exemple.test", Uuid::new_v4().simple()),
        presence: true,
        personnes,
        site_web: String::new(),
    }
}

/// Le refus du nombre de personnes ne dit pas qui est sur la liste, et une réponse libre au nom d'un élève
/// protégé reste cachée aux tiers.
#[tokio::test]
async fn l_invitation_ne_revele_ni_la_liste_ni_l_eleve_protege() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);

    let id = ent.inv_creer(etab, a, ar, &evenement(true)).await.unwrap();
    let invites = InvInvitesAjoutBody {
        classes: vec![],
        personnes: vec![InvPersonneBody {
            prenom: "Ada".into(),
            nom: "Listee".into(),
            naissance: None,
            email: None,
        }],
    };
    ent.inv_ajouter_invites(etab, a, ar, id, &invites)
        .await
        .unwrap();
    ent.inv_statut(etab, a, ar, id, "publie").await.unwrap();
    let slug = ent
        .inv_liste(etab, a, ar)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == id)
        .unwrap()
        .slug;
    let connu = ent
        .inv_repondre(etab, &slug, &reponse("Ada", "Listee", 9))
        .await
        .expect_err("trop");
    let inconnu = ent
        .inv_repondre(etab, &slug, &reponse("Aucun", "Personne", 9))
        .await
        .expect_err("trop");
    assert_eq!(connu.to_string(), inconnu.to_string());

    let id = ent.inv_creer(etab, a, ar, &evenement(false)).await.unwrap();
    let classes = ent.inv_detail(etab, a, ar, id).await.unwrap().classes;
    ent.inv_ajouter_invites(
        etab,
        a,
        ar,
        id,
        &InvInvitesAjoutBody {
            classes,
            personnes: vec![],
        },
    )
    .await
    .unwrap();
    let (eleve, prenom, nom): (Uuid, String, String) = sqlx::query_as(
        "SELECT eleve_id, prenom, nom FROM ent_inv_invite
          WHERE etablissement_id = $1 AND evenement_id = $2 AND eleve_id IS NOT NULL LIMIT 1",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.inv_statut(etab, a, ar, id, "publie").await.unwrap();
    let slug = ent
        .inv_liste(etab, a, ar)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == id)
        .unwrap()
        .slug;
    ent.poser_confidentialite_a(
        "direction",
        PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: eleve,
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
    ent.inv_repondre(etab, &slug, &reponse(&prenom, &nom, 1))
        .await
        .unwrap();
    let tiers = ent.inv_detail(etab, a, ar, id).await.unwrap();
    assert!(
        tiers.reponses.is_empty(),
        "le nom de l'élève protégé est lisible par un tiers"
    );
    let direction = ent
        .inv_detail(etab, c.direction.user_id, "direction", id)
        .await
        .unwrap();
    assert_eq!(direction.reponses.len(), 1);
}

async fn envois(ent: &PgEnt, etab: Uuid, email: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_accueil_public_envoi WHERE etablissement_id = $1 AND destinataire = $2")
        .bind(etab)
        .bind(email)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

/// Redemander le même créneau n'envoie rien, et les gestes d'un compte sont plafonnés.
#[tokio::test]
async fn les_courriels_de_partenariat_sont_bornes() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.cpe.user_id, "cpe");
    let fiche = PartOffreBody {
        titre: "Stage".into(),
        partenaire: "Association".into(),
        inscription_en_ligne: true,
        catalogue_public: true,
        ..Default::default()
    };
    let offre = ent.part_creer(etab, a, ar, &fiche).await.unwrap();
    ent.part_statut(etab, a, ar, offre, "publie").await.unwrap();
    let debut = Utc::now() + Duration::days(8);
    let creneau = ent
        .part_ajouter_date(
            etab,
            a,
            ar,
            offre,
            &PartDateBody {
                nature: "creneau".into(),
                titre: "Groupe 1".into(),
                debut,
                fin: debut + Duration::hours(1),
                lieu: "Salle 3".into(),
                places: None,
            },
        )
        .await
        .unwrap();
    let parent = parent_de(&ent, etab, c.eleve_lea_id).await;
    let email = format!("part-{}@exemple.test", Uuid::new_v4().simple());
    let demande = PartInscrireBody {
        eleve_id: c.eleve_lea_id,
        creneau_id: Some(creneau),
        contact_email: email.clone(),
        ..Default::default()
    };
    let inscription = ent
        .part_inscrire_famille(etab, parent, "parent", offre, &demande)
        .await
        .unwrap();
    let avant = envois(&ent, etab, &email).await;
    ent.part_creneau_famille(etab, parent, "parent", inscription, Some(creneau))
        .await
        .unwrap();
    assert_eq!(envois(&ent, etab, &email).await, avant);

    let mut dernier = Ok(());
    for _ in 0..25 {
        dernier = ent
            .part_creneau_famille(etab, parent, "parent", inscription, Some(creneau))
            .await;
    }
    assert!(dernier.is_err(), "aucun plafond par compte");
}
