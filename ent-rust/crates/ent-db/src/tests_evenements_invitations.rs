//! Invitations à un événement de l'agenda (socle 17, AN4), contre la base locale (feature `labo`).

use chrono::{Duration, Utc};
use ent_types::evenements_invitations::*;
use uuid::Uuid;

use super::tests_inscriptions::{adm, labo};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Événement publié, avec ces comptes pour participants.
async fn evenement(ent: &PgEnt, etab: Uuid, dans_jours: i64, comptes: &[Uuid]) -> Uuid {
    let id = Uuid::new_v4();
    let debut = Utc::now() + Duration::days(dans_jours);
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_agenda_evenement (id, etablissement_id, type_code, titre, debut, fin, jour_debut, jour_fin,
                organisateur_user_id, statut)
         VALUES ($1,$2,'fete','Fête de fin d''année',$3,$4,$5,$5,$6,'publie')",
    )
    .bind(id)
    .bind(etab)
    .bind(debut)
    .bind(debut + Duration::hours(2))
    .bind(debut.date_naive())
    .bind(Uuid::new_v4())
    .execute(&mut *tx)
    .await
    .unwrap();
    for u in comptes {
        sqlx::query(
            "INSERT INTO ent_agenda_participant (id, etablissement_id, evenement_id, user_id, role, source)
             VALUES ($1,$2,$3,$4,'invite','nominatif')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(u)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    id
}

fn reglage(places: i32, avant_heures: Option<i64>) -> ReglageInvitationBody {
    ReglageInvitationBody {
        places: Some(places),
        accompagnants_max: 1,
        reponse_avant: avant_heures.map(|h| Utc::now() + Duration::hours(h)),
        message: "Venez nombreux.".into(),
    }
}

fn vient(vient: bool, accompagnants: i16) -> ReponseInvitationBody {
    ReponseInvitationBody {
        vient,
        accompagnants,
    }
}

fn externe(t: &TableauInvitationDto, nom: &str) -> (Uuid, String) {
    let l = t.invites.iter().find(|i| i.nom == nom).unwrap();
    (l.id, l.etat.clone())
}

#[tokio::test]
async fn places_liste_attente_et_reponse_de_la_famille() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let parent = c.parent_lea.user_id;
    let ev = evenement(&ent, etab, 20, &[parent]).await;
    ent.evt_inv_regler(etab, a, ar, ev, &reglage(2, None))
        .await
        .unwrap();
    // Tant que l'invitation est en brouillon, la famille ne la voit pas.
    let vues = ent.evt_inv_miennes(etab, parent).await.unwrap();
    assert!(vues.iter().all(|i| i.evenement_id != ev));
    assert_eq!(ent.evt_inv_ouvrir(etab, a, ar, ev).await.unwrap(), 1);
    assert_eq!(ent.evt_inv_ouvrir(etab, a, ar, ev).await.unwrap(), 0);
    let mienne = ent
        .evt_inv_miennes(etab, parent)
        .await
        .unwrap()
        .into_iter()
        .find(|i| i.evenement_id == ev)
        .unwrap();
    assert_eq!((mienne.etat.as_str(), mienne.close), ("invite", false));

    let bilan = ent
        .evt_inv_importer(
            etab,
            a,
            ar,
            ev,
            &ImportInvitesBody {
                texte: "Ami Un\nAmi Deux ; deux@exemple.test\nami un\nX ; pas-une-adresse".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!((bilan.ajoutes, bilan.doublons, bilan.rejetes), (2, 1, 1));
    let t = ent.evt_inv_tableau(etab, a, ar, ev).await.unwrap();
    let (un, _) = externe(&t, "Ami Un");
    let (deux, _) = externe(&t, "Ami Deux");

    ent.evt_inv_saisir(etab, a, ar, ev, un, &vient(true, 0))
        .await
        .unwrap();
    let r = ent
        .evt_inv_repondre(etab, parent, mienne.id, &vient(true, 1))
        .await
        .unwrap();
    assert_eq!(r.etat, "attente");
    // Personne ne double la liste d'attente.
    ent.evt_inv_saisir(etab, a, ar, ev, deux, &vient(true, 0))
        .await
        .unwrap();
    let t = ent.evt_inv_tableau(etab, a, ar, ev).await.unwrap();
    assert_eq!(externe(&t, "Ami Deux").1, "attente");
    // Une place se libère : la première de la file est servie.
    ent.evt_inv_saisir(etab, a, ar, ev, un, &vient(false, 0))
        .await
        .unwrap();
    let t = ent.evt_inv_tableau(etab, a, ar, ev).await.unwrap();
    assert_eq!((t.places_prises, t.en_attente), (2, 1));
    // Réduire libère une place pour le suivant ; reprendre plus ne fait pas perdre la sienne.
    let r = ent
        .evt_inv_repondre(etab, parent, mienne.id, &vient(true, 0))
        .await
        .unwrap();
    assert_eq!((r.etat.as_str(), r.accompagnants), ("vient", 0));
    assert!(matches!(
        ent.evt_inv_repondre(etab, parent, mienne.id, &vient(true, 1))
            .await,
        Err(EntDbError::Refus(..))
    ));
    let t = ent.evt_inv_tableau(etab, a, ar, ev).await.unwrap();
    assert_eq!((t.places_prises, t.en_attente), (2, 0));
}

#[tokio::test]
async fn date_limite_droits_derniere_place_et_export() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let parent = c.parent_lea.user_id;
    let ev = evenement(&ent, etab, 20, &[parent]).await;
    // Une famille ne gère rien.
    assert!(matches!(
        ent.evt_inv_regler(etab, parent, "parent", ev, &reglage(1, None))
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.evt_inv_regler(etab, a, ar, ev, &reglage(1, Some(-1)))
        .await
        .unwrap();
    ent.evt_inv_ouvrir(etab, a, ar, ev).await.unwrap();
    let mienne = ent
        .evt_inv_miennes(etab, parent)
        .await
        .unwrap()
        .into_iter()
        .find(|i| i.evenement_id == ev)
        .unwrap();
    assert!(mienne.close);
    assert!(matches!(
        ent.evt_inv_repondre(etab, parent, mienne.id, &vient(true, 0))
            .await,
        Err(EntDbError::Refus(..))
    ));
    // Un autre compte ne répond pas à sa place.
    assert!(ent
        .evt_inv_repondre(etab, a, mienne.id, &vient(true, 0))
        .await
        .is_err());
    ent.evt_inv_importer(
        etab,
        a,
        ar,
        ev,
        &ImportInvitesBody {
            texte: "=HYPERLINK(1)\nAutre".into(),
        },
    )
    .await
    .unwrap();
    let t = ent.evt_inv_tableau(etab, a, ar, ev).await.unwrap();
    let (x, _) = externe(&t, "=HYPERLINK(1)");
    let (y, _) = externe(&t, "Autre");
    // Deux saisies en même temps pour la dernière place : une seule la prend.
    let oui = vient(true, 0);
    let (r1, r2) = tokio::join!(
        ent.evt_inv_saisir(etab, a, ar, ev, x, &oui),
        ent.evt_inv_saisir(etab, a, ar, ev, y, &oui),
    );
    r1.unwrap();
    r2.unwrap();
    let t = ent.evt_inv_tableau(etab, a, ar, ev).await.unwrap();
    assert_eq!((t.places_prises, t.en_attente), (1, 1));
    let csv = ent.evt_inv_csv(etab, a, ar, ev).await.unwrap();
    assert!(csv.contains("\"'=HYPERLINK(1)\""));
}

#[tokio::test]
async fn noms_sans_compte_effaces_soixante_jours_apres() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let ev = evenement(&ent, etab, 20, &[c.parent_lea.user_id]).await;
    ent.evt_inv_regler(etab, a, ar, ev, &reglage(10, None))
        .await
        .unwrap();
    ent.evt_inv_ouvrir(etab, a, ar, ev).await.unwrap();
    ent.evt_inv_importer(
        etab,
        a,
        ar,
        ev,
        &ImportInvitesBody {
            texte: "Ancien Élève".into(),
        },
    )
    .await
    .unwrap();
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    sqlx::query(
        "UPDATE ent_agenda_evenement SET debut = now() - interval '61 days 2 hours',
                fin = now() - interval '61 days' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(ev)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    ent.purger_accueil_public().await.unwrap();
    let t = ent.evt_inv_tableau(etab, a, ar, ev).await.unwrap();
    assert_eq!(t.invites.len(), 1);
    assert!(!t.invites[0].externe);
}
