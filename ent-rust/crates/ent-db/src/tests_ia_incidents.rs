//! Socle 30, lot CH5b : incidents d'accès à une conversation (migration 2609), contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Une personne ouvre, une autre valide : même personne, auteur, ou sans droit refusés ; avant validation aucun accès | `double_validation_et_acces` |
//! | Accès 7 jours journalisé ; hors fenêtre refusé ; la conversation est gelée (purge, effacement) jusqu'à la clôture ; l'auteur est informé | `fenetre_gel_et_information` |

use super::*;
use crate::ia_repo::IaReglageModif;
use crate::tests_paie_rh1::donner;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn preparer(ent: &PgEnt, cast: &LaboCast) -> (Uuid, Uuid, Uuid, Uuid) {
    let etab = cast.etablissement_id;
    let (adm, dir, prof) = (
        cast.admin.user_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    donner(
        ent,
        etab,
        adm,
        &["ia.parametrer", "ia.utiliser", "ia.journal.lire"],
    )
    .await;
    donner(ent, etab, dir, &["ia.utiliser", "ia.journal.lire"]).await;
    donner(ent, etab, prof, &["ia.utiliser"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            formation_obligatoire: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let conv = ent
        .ia_conversation_creer(etab, prof, "prof", None, "Titre confidentiel")
        .await
        .unwrap();
    ent.ia_conversation_ajouter(
        etab,
        prof,
        "prof",
        conv,
        crate::ia_conversations::AuteurMessage::Personne,
        "Texte confidentiel",
    )
    .await
    .unwrap();
    (adm, dir, prof, conv)
}

#[tokio::test]
async fn double_validation_et_acces() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, dir, prof, conv) = preparer(&ent, &cast).await;
    // Sans le droit, rien ne s'ouvre ; motif inconnu refusé ; un auteur n'ouvre pas sur lui-même.
    assert!(ent
        .ia_incident_ouvrir(etab, prof, "prof", conv, "autre")
        .await
        .is_err());
    assert!(ent
        .ia_incident_ouvrir(etab, adm, "admin", conv, "texte libre")
        .await
        .is_err());
    let inc = ent
        .ia_incident_ouvrir(etab, adm, "admin", conv, "fuite_donnees")
        .await
        .unwrap();
    // Un seul incident en cours par conversation.
    assert!(ent
        .ia_incident_ouvrir(etab, dir, "direction", conv, "autre")
        .await
        .is_err());
    // Avant validation : aucun accès, même pour l'ouvreur.
    assert!(ent
        .ia_incident_lire_conversation(etab, adm, "admin", inc)
        .await
        .is_err());
    // Même personne : refusé ; l'auteur : refusé ; sans droit : refusé.
    assert!(ent
        .ia_incident_decider(etab, adm, "admin", inc, true)
        .await
        .is_err());
    assert!(ent
        .ia_incident_decider(etab, prof, "prof", inc, true)
        .await
        .is_err());
    // Une autre personne valide.
    let v = ent
        .ia_incident_decider(etab, dir, "direction", inc, true)
        .await
        .unwrap();
    assert_eq!(v.etat, "valide");
    assert!(v.acces_jusqu_au.is_some());
    // Décision définitive.
    assert!(ent
        .ia_incident_decider(etab, dir, "direction", inc, false)
        .await
        .is_err());
    // La base elle-même refuse deux fois la même personne.
    let r = sqlx::query("UPDATE ent_ia_incident SET decide_par = ouvert_par WHERE id = $1")
        .bind(inc)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
    // Lecture : le contenu est celui de l'auteur, la lecture est journalisée.
    let c = ent
        .ia_incident_lire_conversation(etab, adm, "admin", inc)
        .await
        .unwrap();
    assert_eq!(c.resume.titre, "Titre confidentiel");
    assert_eq!(c.messages[0].contenu, "Texte confidentiel");
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ia_incident_acces WHERE incident_id = $1 AND user_id = $2",
    )
    .bind(inc)
    .bind(adm)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn fenetre_gel_et_information() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, dir, prof, conv) = preparer(&ent, &cast).await;
    let inc = ent
        .ia_incident_ouvrir(etab, adm, "admin", conv, "contenu_illicite")
        .await
        .unwrap();
    // L'auteur est informé, sans savoir qui a ouvert.
    let mien = ent.ia_incidents_me_concernant(etab, prof).await.unwrap();
    assert_eq!(mien.len(), 1);
    assert_eq!(mien[0].motif, "contenu_illicite");
    assert!(ent
        .ia_incidents_me_concernant(etab, dir)
        .await
        .unwrap()
        .is_empty());
    // Gel : l'auteur n'efface pas, la purge à l'échéance épargne la conversation.
    assert!(ent
        .ia_conversation_effacer(etab, prof, "prof", conv)
        .await
        .is_err());
    sqlx::query("UPDATE ent_ia_conversation SET cree_le = now() - interval '3 days', effacer_apres = now() - interval '1 minute' WHERE id = $1")
        .bind(conv)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.ia_conversations_purger(etab).await.unwrap();
    let reste: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ia_conversation WHERE id = $1")
        .bind(conv)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(reste, 1, "gelée : non purgée");
    // Validation puis fenêtre dépassée : refus.
    ent.ia_incident_decider(etab, dir, "direction", inc, true)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_ia_incident SET decide_le = now() - interval '8 days', acces_jusqu_au = now() - interval '1 day' WHERE id = $1")
        .bind(inc)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .ia_incident_lire_conversation(etab, adm, "admin", inc)
        .await
        .is_err());
    // Clôture : l'accès cesse et la purge reprend.
    ent.ia_incident_clore(etab, dir, "direction", inc)
        .await
        .unwrap();
    assert!(ent
        .ia_incident_lire_conversation(etab, adm, "admin", inc)
        .await
        .is_err());
    ent.ia_conversations_purger(etab).await.unwrap();
    let reste: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ia_conversation WHERE id = $1")
        .bind(conv)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(reste, 0, "dégelée : purgée");
}
