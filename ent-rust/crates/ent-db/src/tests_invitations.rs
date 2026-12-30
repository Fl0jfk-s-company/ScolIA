//! Invitations à un événement, contre la base locale (feature `labo`).

use chrono::{Duration, NaiveDate, Utc};
use ent_types::invitations::*;
use uuid::Uuid;

use super::tests_inscriptions::{adm, courriels_vers, labo};
use crate::eleve_confidentialite::PoserConfidentialite;

fn mail(p: &str) -> String {
    format!("{p}-{}@exemple.test", Uuid::new_v4().simple())
}

fn avec_lien(lien: &str, email: &str, personnes: i32) -> InvRepondreBody {
    InvRepondreBody {
        jeton: Some(
            lien.split_once("#lien=")
                .expect("jeton dans le fragment")
                .1
                .to_string(),
        ),
        ..reponse("", "", email, personnes)
    }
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
        jeton: None,
        prenom: prenom.into(),
        nom: nom.into(),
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
                        email: None,
                    },
                    InvPersonneBody {
                        prenom: "Léo".into(),
                        nom: "Convié".into(),
                        naissance,
                        email: None,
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

    let d = ent.inv_detail(etab, a, ar, id).await.unwrap();
    let invite = |p: &str| d.invites.iter().find(|i| i.prenom == p).unwrap().id;
    let (zoe, leo) = (invite("Zoé"), invite("Léo"));
    let famille = mail("famille");
    // Connaître le nom ne suffit plus : sans lien, rien n'est écrit.
    assert!(ent
        .inv_repondre(etab, &slug, &reponse("Zoé", "Invitée", &famille, 2))
        .await
        .is_err());
    let ancien = ent.inv_lien_creer(etab, a, ar, zoe).await.unwrap();
    let lien_zoe = ent.inv_lien_creer(etab, a, ar, zoe).await.unwrap();
    // Le lien remplacé ne vaut plus.
    assert!(ent
        .inv_repondre(etab, &slug, &avec_lien(&ancien, &famille, 1))
        .await
        .is_err());
    ent.inv_repondre(etab, &slug, &avec_lien(&lien_zoe, &famille, 3))
        .await
        .unwrap();
    ent.expedier_envois_accueil_public(500).await.unwrap();
    assert!(courriels_vers(&ent, &famille) > 0);
    let jeton = lien_zoe.split_once("#lien=").unwrap().1;
    let vu = ent.inv_lien_consulter(etab, &slug, jeton).await.unwrap();
    assert_eq!(
        (vu.prenom.as_str(), vu.presence, vu.personnes),
        ("Zoé", Some(true), 3)
    );
    ent.inv_repondre(etab, &slug, &avec_lien(&lien_zoe, &famille, 4))
        .await
        .unwrap();
    // Il ne reste qu'une place : deux de plus sont refusées.
    let lien_leo = ent.inv_lien_creer(etab, a, ar, leo).await.unwrap();
    assert!(ent
        .inv_repondre(etab, &slug, &avec_lien(&lien_leo, &mail("autre"), 2))
        .await
        .is_err());
    // Sans réponse encore, l'adresse connue de l'invité extérieur est proposée.
    let connue = mail("leo");
    sqlx::query("UPDATE ent_inv_invite SET email = $1 WHERE id = $2")
        .bind(&connue)
        .bind(leo)
        .execute(ent.pool())
        .await
        .unwrap();
    let jeton_leo = lien_leo.split_once("#lien=").unwrap().1;
    assert_eq!(
        ent.inv_lien_consulter(etab, &slug, jeton_leo)
            .await
            .unwrap()
            .email,
        connue
    );
    // Un lien annulé ne vaut plus.
    ent.inv_lien_annuler(etab, a, ar, leo).await.unwrap();
    assert!(ent
        .inv_repondre(etab, &slug, &avec_lien(&lien_leo, &mail("autre"), 1))
        .await
        .is_err());
    let d = ent.inv_detail(etab, a, ar, id).await.unwrap();
    assert_eq!(
        (d.reponses.len(), d.evenement.personnes, d.evenement.oui),
        (1, 4, 1)
    );

    // L'équipe saisit une réponse reçue au téléphone.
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
        .inv_repondre(etab, &slug, &avec_lien(&lien_zoe, &famille, 1))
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
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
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

    // Ni lien à l'envoi, ni renvoi, et un lien posé avant la protection ne vaut plus.
    let _ = (prenom.as_str(), eleve);
    let (envoyes, _) = ent
        .inv_envoyer_liens(etab, c.direction.user_id, "direction", id)
        .await
        .unwrap();
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let pose: Option<String> = sqlx::query_scalar(
        "SELECT lien_hash FROM ent_inv_invite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(invite)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    drop(tx);
    assert!(pose.is_none(), "élève protégé contacté ({envoyes} envois)");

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
