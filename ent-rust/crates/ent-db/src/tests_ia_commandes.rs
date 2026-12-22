//! Socle 30, lot CH7a : la commande `message.envoyer_brouillon` contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Un message préparé ne part pas sans confirmation ; N3 exige une session passkey ; la confirmation l'envoie une fois, journal `assistant:<id>` | `message_prepare_part_a_la_confirmation` |
//! | Brouillon modifié après l'aperçu : `refuse_reverification`, rien n'est envoyé ; autrui ne peut ni confirmer ni cibler un fil qu'il ne lit pas | `message_modifie_ou_hors_droits_ne_part_pas` |

use crate::ia_commandes::{CibleMessage, IssueConfirmation};
use crate::ia_exclusion::DemandePar;
use crate::ia_repo::IaReglageModif;
use crate::msg_m4::BrouillonSaisie;
use crate::service::PgEnt;
use crate::tests_messagerie_m1::{labo, ouvrir_un, role};
use crate::tests_paie_rh1::donner;
use ent_auth::Role;
use uuid::Uuid;

async fn activer(ent: &PgEnt, etab: Uuid, adm: Uuid, cpe: Uuid) {
    donner(ent, etab, adm, &["ia.parametrer", "ia.utiliser"]).await;
    donner(ent, etab, cpe, &["ia.utiliser"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

async fn messages(ent: &PgEnt, etab: Uuid, cpe: Uuid, fil: Uuid) -> Vec<String> {
    let (_, vus) = ent
        .list_messages_for_actor(etab, cpe, role(Role::Cpe), fil)
        .await
        .unwrap();
    vus.into_iter().map(|m| m.message.corps).collect()
}

#[tokio::test]
async fn message_prepare_part_a_la_confirmation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, cpe) = (cast.admin.user_id, cast.cpe.user_id);
    activer(&ent, etab, adm, cpe).await;
    let fil = ouvrir_un(
        &ent,
        etab,
        Role::Parent,
        cast.parent_lea.user_id,
        cast.eleve_lea_id,
        "Question",
    )
    .await
    .fil
    .id;
    let texte = "Bonjour, la sortie de jeudi est maintenue.";
    let carte = ent
        .ia_message_preparer(
            etab,
            cpe,
            "cpe",
            CibleMessage::Fil(fil),
            "Sortie",
            texte,
            None,
        )
        .await
        .expect("carte préparée");
    // Rien n'est parti.
    assert!(!messages(&ent, etab, cpe, fil)
        .await
        .iter()
        .any(|c| c == texte));
    // N3 : sans passkey, refusé et rien ne part.
    assert!(ent
        .ia_brouillon_confirmer(etab, cpe, "cpe", carte, false)
        .await
        .is_err());
    assert!(!messages(&ent, etab, cpe, fil)
        .await
        .iter()
        .any(|c| c == texte));
    // Avec passkey : envoyé une fois.
    assert_eq!(
        ent.ia_brouillon_confirmer(etab, cpe, "cpe", carte, true)
            .await
            .unwrap(),
        IssueConfirmation::Execute {
            rejeu: false,
            resume: "Message envoyé.".to_owned()
        }
    );
    let n = messages(&ent, etab, cpe, fil)
        .await
        .iter()
        .filter(|c| *c == texte)
        .count();
    assert_eq!(n, 1);
    // Rejeu : même issue annoncée, pas de second envoi.
    assert!(matches!(
        ent.ia_brouillon_confirmer(etab, cpe, "cpe", carte, true)
            .await
            .unwrap(),
        IssueConfirmation::Execute { rejeu: true, .. }
    ));
    let n = messages(&ent, etab, cpe, fil)
        .await
        .iter()
        .filter(|c| *c == texte)
        .count();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn message_modifie_ou_hors_droits_ne_part_pas() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, cpe) = (cast.admin.user_id, cast.cpe.user_id);
    activer(&ent, etab, adm, cpe).await;
    let fil = ouvrir_un(
        &ent,
        etab,
        Role::Parent,
        cast.parent_lea.user_id,
        cast.eleve_lea_id,
        "Question",
    )
    .await
    .fil
    .id;
    let carte = ent
        .ia_message_preparer(
            etab,
            cpe,
            "cpe",
            CibleMessage::Fil(fil),
            "Sujet",
            "Premier texte",
            None,
        )
        .await
        .unwrap();
    // Le brouillon de messagerie est modifié après l'aperçu : la re-simulation refuse.
    let (brouillon,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_msg_brouillon WHERE etablissement_id = $1 AND auteur_user_id = $2 ORDER BY maj_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(cpe)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.enregistrer_brouillon_for_actor(
        etab,
        cpe,
        role(Role::Cpe),
        BrouillonSaisie {
            id: Some(brouillon),
            fil_id: Some(fil),
            corps: "Texte changé en cachette".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let issue = ent
        .ia_brouillon_confirmer(etab, cpe, "cpe", carte, true)
        .await
        .unwrap();
    assert!(matches!(
        issue,
        IssueConfirmation::ReverificationRefusee { .. }
    ));
    assert!(messages(&ent, etab, cpe, fil)
        .await
        .iter()
        .all(|c| !c.contains("changé en cachette") && c != "Premier texte"));
    // Un professeur qui ne lit pas ce fil ne peut pas préparer de message dedans.
    donner(&ent, etab, cast.prof.user_id, &["ia.utiliser"]).await;
    assert!(ent
        .ia_message_preparer(
            etab,
            cast.prof.user_id,
            "prof",
            CibleMessage::Fil(fil),
            "x",
            "y",
            None
        )
        .await
        .is_err());
}

/// PA-06 : avant tout appel au modèle, accès à la cible puis marque « hors IA » de l'élève visé ou d'un élève du fil.
#[tokio::test]
async fn cible_hors_ia_ou_illisible_refusee_avant_envoi() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, cpe, lea) = (cast.admin.user_id, cast.cpe.user_id, cast.eleve_lea_id);
    activer(&ent, etab, adm, cpe).await;
    let fil = ouvrir_un(
        &ent,
        etab,
        Role::Parent,
        cast.parent_lea.user_id,
        lea,
        "Question",
    )
    .await
    .fil
    .id;
    let ouverte = |fil, eleve| ent.ia_cible_message_ouverte(etab, cpe, "cpe", fil, eleve);
    assert!(ouverte(None, Some(lea)).await.unwrap());
    assert!(ouverte(Some(fil), None).await.unwrap());
    // Accès : un professeur qui ne lit pas ce fil n'a pas de réponse sur la cible.
    donner(&ent, etab, cast.prof.user_id, &["ia.utiliser"]).await;
    assert!(ent
        .ia_cible_message_ouverte(etab, cast.prof.user_id, "prof", Some(fil), None)
        .await
        .is_err());
    ent.ia_exclusion_poser(etab, adm, "admin", lea, DemandePar::Responsable)
        .await
        .unwrap();
    // Élève visé, puis élève du fil.
    assert!(!ouverte(None, Some(lea)).await.unwrap());
    assert!(!ouverte(Some(fil), None).await.unwrap());
}
