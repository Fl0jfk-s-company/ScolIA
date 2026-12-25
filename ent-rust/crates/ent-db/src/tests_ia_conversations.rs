//! Socle 30, lot CH5a : conversations de l'assistant (migrations 2606 et 2607), contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Propriétaire seul : autrui (même la direction) obtient « introuvable » ; texte scellé en base | `proprietaire_seul_et_texte_scelle` |
//! | Effacement à l'échéance et à la demande ; messages emportés | `effacement_echeance_et_demande` |
//! | Usage conditionné à l'activation ; formation exigée si l'établissement l'a demandée ; préférences typées | `usage_formation_preferences` |

use super::*;
use crate::ia_conversations::{AuteurMessage, PreferenceIa};
use crate::ia_repo::IaReglageModif;
use crate::tests_paie_rh1::donner;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn activer(ent: &PgEnt, etab: Uuid, adm: Uuid, formation: bool) {
    donner(ent, etab, adm, &["ia.parametrer", "ia.utiliser"]).await;
    sqlx::query("DELETE FROM ent_ia_reglage WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            formation_obligatoire: Some(formation),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn proprietaire_seul_et_texte_scelle() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof, dir) = (
        cast.admin.user_id,
        cast.prof.user_id,
        cast.direction.user_id,
    );
    activer(&ent, etab, adm, false).await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    donner(&ent, etab, dir, &["ia.utiliser", "ia.journal.lire"]).await;

    let id = ent
        .ia_conversation_creer(etab, prof, "prof", None, "Mon titre")
        .await
        .unwrap();
    let r1 = ent
        .ia_conversation_ajouter(
            etab,
            prof,
            "prof",
            id,
            AuteurMessage::Personne,
            "Bonjour secret",
        )
        .await
        .unwrap();
    let r2 = ent
        .ia_conversation_ajouter(
            etab,
            prof,
            "prof",
            id,
            AuteurMessage::Assistant,
            "Réponse secrète",
        )
        .await
        .unwrap();
    assert_eq!((r1, r2), (1, 2));

    // Le texte est scellé en base, lisible par le propriétaire seulement.
    let (titre, contenu): (String, String) = sqlx::query_as(
        "SELECT c.titre, m.contenu FROM ent_ia_conversation c JOIN ent_ia_message m ON m.conversation_id = c.id AND m.rang = 1 WHERE c.id = $1",
    )
    .bind(id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(!titre.contains("Mon titre") && !contenu.contains("Bonjour"));
    let c = ent
        .ia_conversation_lire(etab, prof, "prof", id)
        .await
        .unwrap();
    assert_eq!(c.resume.titre, "Mon titre");
    assert_eq!(
        c.messages
            .iter()
            .map(|m| m.contenu.as_str())
            .collect::<Vec<_>>(),
        ["Bonjour secret", "Réponse secrète"]
    );
    assert_eq!(
        ent.ia_conversations_lister(etab, prof, "prof", 10)
            .await
            .unwrap()
            .len(),
        1
    );

    // Autrui, direction comprise : introuvable, pour lire, écrire et effacer ; sa liste est vide.
    for (u, role) in [(dir, "direction"), (adm, "admin")] {
        assert!(ent.ia_conversation_lire(etab, u, role, id).await.is_err());
        assert!(ent
            .ia_conversation_ajouter(etab, u, role, id, AuteurMessage::Personne, "intrus")
            .await
            .is_err());
        assert!(ent
            .ia_conversation_effacer(etab, u, role, id)
            .await
            .is_err());
        assert!(ent
            .ia_conversations_lister(etab, u, role, 10)
            .await
            .unwrap()
            .is_empty());
    }
    // Message vide ou trop long refusés.
    assert!(ent
        .ia_conversation_ajouter(etab, prof, "prof", id, AuteurMessage::Personne, "  ")
        .await
        .is_err());
    // Élève inconnu refusé.
    assert!(ent
        .ia_conversation_creer(etab, prof, "prof", Some(Uuid::new_v4()), "")
        .await
        .is_err());
}

#[tokio::test]
async fn effacement_echeance_et_demande() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    activer(&ent, etab, adm, false).await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;

    let a = ent
        .ia_conversation_creer(etab, prof, "prof", None, "A")
        .await
        .unwrap();
    let b = ent
        .ia_conversation_creer(etab, prof, "prof", None, "B")
        .await
        .unwrap();
    ent.ia_conversation_ajouter(etab, prof, "prof", a, AuteurMessage::Personne, "x")
        .await
        .unwrap();
    // L'échéance est à 30 jours au plus (la base le garantit).
    assert!(sqlx::query(
        "UPDATE ent_ia_conversation SET effacer_apres = cree_le + interval '31 days' WHERE id = $1"
    )
    .bind(a)
    .execute(ent.pool_verif())
    .await
    .is_err());
    // Échéance dépassée : invisible, puis purgée avec ses messages.
    sqlx::query("UPDATE ent_ia_conversation SET cree_le = now() - interval '40 days', effacer_apres = now() - interval '10 days' WHERE id = $1")
        .bind(a)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .ia_conversation_lire(etab, prof, "prof", a)
        .await
        .is_err());
    assert_eq!(ent.ia_conversations_purger(etab).await.unwrap(), 1);
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_ia_message WHERE conversation_id = $1")
            .bind(a)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 0);
    // Effacement à la demande.
    ent.ia_conversation_effacer(etab, prof, "prof", b)
        .await
        .unwrap();
    assert!(ent
        .ia_conversation_lire(etab, prof, "prof", b)
        .await
        .is_err());
}

#[tokio::test]
async fn usage_formation_preferences() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    donner(&ent, etab, prof, &["ia.utiliser"]).await;

    // Assistant coupé : aucun usage.
    activer(&ent, etab, adm, false).await;
    ent.ia_desactiver(etab, adm, "admin").await.unwrap();
    assert!(ent
        .ia_conversation_creer(etab, prof, "prof", None, "")
        .await
        .is_err());

    // Formation exigée : refus tant qu'elle n'est pas suivie, puis accès.
    activer(&ent, etab, adm, true).await;
    sqlx::query("DELETE FROM ent_ia_formation WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(prof)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .ia_conversation_creer(etab, prof, "prof", None, "")
        .await
        .is_err());
    ent.ia_formation_suivie(etab, prof, "prof").await.unwrap();
    ent.ia_formation_suivie(etab, prof, "prof").await.unwrap();
    ent.ia_conversation_creer(etab, prof, "prof", None, "")
        .await
        .unwrap();

    // Préférences typées : défaut, pose, refus hors liste.
    assert_eq!(
        ent.ia_preference_lire(etab, prof, "prof").await.unwrap(),
        PreferenceIa::default()
    );
    let p = PreferenceIa {
        ton: "court".into(),
        langue: "en".into(),
    };
    ent.ia_preference_poser(etab, prof, "prof", &p)
        .await
        .unwrap();
    assert_eq!(ent.ia_preference_lire(etab, prof, "prof").await.unwrap(), p);
    assert!(ent
        .ia_preference_poser(
            etab,
            prof,
            "prof",
            &PreferenceIa {
                ton: "bavard".into(),
                langue: "fr".into()
            }
        )
        .await
        .is_err());
    // Sans le droit d'usage : refus.
    assert!(ent
        .ia_preference_lire(etab, cast.parent_lea.user_id, "parent")
        .await
        .is_err());
}
