//! Invitations à un événement, contre la base locale (feature `labo`).

use chrono::{Duration, NaiveDate, Utc};
use ent_types::invitations::*;
use uuid::Uuid;

use super::tests_inscriptions::{adm, courriels_vers, labo};
use crate::eleve_confidentialite::PoserConfidentialite;

fn mail(p: &str) -> String {
    format!("{p}-{}@exemple.test", Uuid::new_v4().simple())
}

fn evenement() -> InvEvenementBody {
    let debut = Utc::now() + Duration::days(20);
    InvEvenementBody {
        titre: "Remise des diplômes".into(),
        introduction: "Venez nombreux.".into(),
        theme: "remise_diplome".into(),
        lieu: "Gymnase".into(),
        debut,
        fin: debut + Duration::hours(2),
        cloture_le: None,
        places_max: Some(5),
        personnes_max: 4,
        liste_obligatoire: true,
        destinataires: vec![],
        conservation_mois: 6,
    }
}

fn reponse(prenom: &str, nom: &str, email: &str, personnes: i32) -> InvRepondreBody {
    InvRepondreBody {
        prenom: prenom.into(),
        nom: nom.into(),
        naissance: None,
        email: email.into(),
        presence: true,
        personnes,
        site_web: String::new(),
    }
}

#[tokio::test]
async fn invitation_de_bout_en_bout() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let id = ent.inv_creer(etab, a, ar, &evenement()).await.unwrap();
    let naissance = NaiveDate::from_ymd_opt(2010, 3, 2);
    let n = ent
        .inv_ajouter_invites(
            etab,
            a,
            ar,
            id,
            &InvInvitesAjoutBody {
                classes: vec![],
                personnes: vec![
                    InvPersonneBody {
                        prenom: "Zoé".into(),
                        nom: "Invitée".into(),
                        naissance,
                    },
                    InvPersonneBody {
                        prenom: "Léo".into(),
                        nom: "Convié".into(),
                        naissance,
                    },
                ],
            },
        )
        .await
        .unwrap();
    assert_eq!(n, 2);
    let slug = ent
        .inv_liste(etab, a, ar)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.id == id)
        .unwrap()
        .slug;

    // Un brouillon n'existe pas pour le public.
    assert!(ent.inv_publique(etab, &slug).await.is_err());
    ent.inv_statut(etab, a, ar, id, "publie").await.unwrap();
    assert!(ent.inv_publique(etab, &slug).await.unwrap().ouvert);

    let famille = mail("famille");
    // Inconnu de la liste : rien n'est écrit, aucun courriel.
    assert!(ent
        .inv_repondre(etab, &slug, &reponse("Ana", "Personne", &famille, 2))
        .await
        .is_err());
    ent.inv_repondre(etab, &slug, &reponse("zoe", "INVITEE", &famille, 3))
        .await
        .unwrap();
    ent.expedier_envois_accueil_public(500).await.unwrap();
    assert!(courriels_vers(&ent, &famille) > 0);

    // Un tiers qui connaît le nom ne peut pas écraser la réponse.
    assert!(ent
        .inv_repondre(etab, &slug, &reponse("Zoé", "Invitée", &mail("tiers"), 1))
        .await
        .is_err());
    // La même adresse la modifie, sans doublon.
    ent.inv_repondre(etab, &slug, &reponse("Zoé", "Invitée", &famille, 4))
        .await
        .unwrap();
    // Il ne reste qu'une place : deux de plus sont refusées.
    assert!(ent
        .inv_repondre(etab, &slug, &reponse("Léo", "Convié", &mail("autre"), 2))
        .await
        .is_err());
    let d = ent.inv_detail(etab, a, ar, id).await.unwrap();
    assert_eq!(
        (d.reponses.len(), d.evenement.personnes, d.evenement.oui),
        (1, 4, 1)
    );

    // L'équipe saisit une réponse reçue au téléphone.
    let leo = d.invites.iter().find(|i| i.prenom == "Léo").unwrap().id;
    ent.inv_saisir(
        etab,
        a,
        ar,
        id,
        &InvSaisieBody {
            invite_id: Some(leo),
            prenom: String::new(),
            nom: String::new(),
            email: String::new(),
            presence: false,
            personnes: 0,
        },
    )
    .await
    .unwrap();
    let csv = ent.inv_export(etab, a, ar, id).await.unwrap();
    assert!(csv.contains("Convié") && csv.contains("non"));

    ent.inv_statut(etab, a, ar, id, "clos").await.unwrap();
    assert!(ent
        .inv_repondre(etab, &slug, &reponse("Zoé", "Invitée", &famille, 1))
        .await
        .is_err());

    // Un élève ou un professeur ne gère pas les invitations.
    assert!(ent.inv_liste(etab, Uuid::new_v4(), "prof").await.is_err());

    ent.inv_supprimer(etab, a, ar, id).await.unwrap();
    assert!(ent.inv_detail(etab, a, ar, id).await.is_err());
}

#[tokio::test]
async fn un_evenement_passe_est_efface_apres_sa_duree() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let mut b = evenement();
    b.debut = Utc::now() - Duration::days(250);
    b.fin = b.debut + Duration::hours(2);
    let ancien = ent.inv_creer(etab, a, ar, &b).await.unwrap();
    let recent = ent.inv_creer(etab, a, ar, &evenement()).await.unwrap();
    ent.purger_accueil_public().await.unwrap();
    let ids: Vec<Uuid> = ent
        .inv_liste(etab, a, ar)
        .await
        .unwrap()
        .iter()
        .map(|e| e.id)
        .collect();
    assert!(!ids.contains(&ancien) && ids.contains(&recent));
}

/// Un élève protégé est traité comme un inconnu par la page publique et n'apparaît pas aux comptes tiers (E7).
#[tokio::test]
async fn un_eleve_protege_est_indiscernable_d_un_inconnu() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let id = ent.inv_creer(etab, a, ar, &evenement()).await.unwrap();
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
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    let (invite, eleve, prenom, nom): (Uuid, Uuid, String, String) = sqlx::query_as(
        "SELECT id, eleve_id, prenom, nom FROM ent_inv_invite
          WHERE etablissement_id = $1 AND evenement_id = $2 AND eleve_id IS NOT NULL LIMIT 1",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .expect("une classe avec au moins un élève actif");
    drop(tx);
    ent.inv_statut(etab, a, ar, id, "publie").await.unwrap();
    let slug = ent.inv_liste(etab, a, ar).await.unwrap()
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

    let email = mail("parent-ecarte");
    let inconnu = ent
        .inv_repondre(etab, &slug, &reponse("Aucun", "Personne", &email, 1))
        .await
        .expect_err("inconnu refusé");
    let protege = ent
        .inv_repondre(etab, &slug, &reponse(&prenom, &nom, &email, 1))
        .await
        .expect_err("protégé refusé de la même façon");
    assert_eq!(inconnu.to_string(), protege.to_string());

    // Le secrétariat, tiers, ne voit ni son nom ni sa fiche dans la liste ni dans l'export.
    let tiers = (c.administratif.user_id, "administratif");
    let d = ent.inv_detail(etab, tiers.0, tiers.1, id).await.unwrap();
    assert!(d.masques >= 1 && d.invites.iter().all(|i| i.id != invite));
    let csv = ent.inv_export(etab, tiers.0, tiers.1, id).await.unwrap();
    assert!(!csv.contains(&format!("{nom};{prenom};")));
    assert!(ent
        .inv_retirer_invite(etab, tiers.0, tiers.1, invite)
        .await
        .is_err());
}
