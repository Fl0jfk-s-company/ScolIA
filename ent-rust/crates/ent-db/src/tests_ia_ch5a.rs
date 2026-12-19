//! Socle 30, lot CH5a : conversations, préférences et formation de l'assistant (2606, 2607). Contre la base locale de test (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Propriétaire seul : la direction et un collègue ne lisent ni n'effacent ; identifiant d'autrui = inconnu | `proprietaire_seul` |
//! | Question, réponse déterministe, texte scellé en base, relu en base | `question_reponse_scellee_et_relue` |
//! | Formation exigée : refus neutre tant qu'elle n'est pas suivie | `formation_exigee_bloque_puis_debloque` |
//! | Effacement à l'échéance et à l'accès suivant ; conservation 0 | `effacement_a_l_echeance` |
//! | Élève hors portée refusé comme inconnu ; coupe-circuit ; famille refusée | `eleve_hors_portee_coupe_circuit_famille` |
//! | Préférences typées | `preferences_typees` |

use super::*;
use crate::ia_repo::IaReglageModif;
use crate::tests_paie_rh1::donner;
use sqlx::Row;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn ouvrir(ent: &PgEnt, etab: Uuid, admin: Uuid, modif: IaReglageModif) {
    donner(
        ent,
        etab,
        admin,
        &["ia.parametrer", "ia.utiliser", "ia.journal.lire"],
    )
    .await;
    ent.ia_parametrer(
        etab,
        admin,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..modif
        },
    )
    .await
    .unwrap();
}

fn est_introuvable<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

#[tokio::test]
async fn question_reponse_scellee_et_relue() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof) = (cast.etablissement_id, cast.admin.user_id, cast.prof.user_id);
    ouvrir(
        &ent,
        etab,
        admin,
        IaReglageModif {
            formation_obligatoire: Some(false),
            ..Default::default()
        },
    )
    .await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    let id = ent
        .ia_conversation_creer(etab, prof, "enseignant", None)
        .await
        .unwrap();
    let c = ent
        .ia_conversation_poser(etab, prof, "enseignant", id, "Que peux-tu faire ?")
        .await
        .unwrap();
    assert_eq!(c.messages.len(), 2);
    assert_eq!(c.messages[0].auteur, "personne");
    assert_eq!(c.messages[0].texte, "Que peux-tu faire ?");
    assert_eq!(c.messages[1].auteur, "assistant");
    assert!(!c.messages[1].avec_modele);
    assert_eq!(c.resume.titre, "Que peux-tu faire ?");
    assert_eq!(c.resume.nb_messages, 2);
    // Le texte est scellé en base : ni la question ni le titre n'y apparaissent en clair.
    let lignes = sqlx::query("SELECT texte_scelle FROM ent_ia_message WHERE conversation_id = $1")
        .bind(id)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(lignes.len(), 2);
    for l in lignes {
        let t: String = l.get("texte_scelle");
        assert!(
            !t.contains("Que peux-tu faire"),
            "texte en clair en base : {t}"
        );
    }
    let titre: String =
        sqlx::query_scalar("SELECT titre_scelle FROM ent_ia_conversation WHERE id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(!titre.contains("Que peux-tu"), "titre en clair en base");
    // Relue en base : une seconde question prend les rangs suivants.
    let c = ent
        .ia_conversation_poser(etab, prof, "enseignant", id, "Combien d'élèves au total ?")
        .await
        .unwrap();
    assert_eq!(c.messages.len(), 4);
    assert_eq!(c.messages[3].rang, 4);
    assert_eq!(c.resume.titre, "Que peux-tu faire ?");
    // Question vide ou trop longue : refusées, rien d'écrit.
    assert!(ent
        .ia_conversation_poser(etab, prof, "enseignant", id, "  ")
        .await
        .is_err());
    assert!(ent
        .ia_conversation_poser(etab, prof, "enseignant", id, &"x".repeat(301))
        .await
        .is_err());
    assert_eq!(
        ent.ia_conversation_lire(etab, prof, "enseignant", id)
            .await
            .unwrap()
            .messages
            .len(),
        4
    );
    assert_eq!(
        ent.ia_conversation_lister(etab, prof, "enseignant")
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn proprietaire_seul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof, dir, cpe) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.prof.user_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    ouvrir(
        &ent,
        etab,
        admin,
        IaReglageModif {
            formation_obligatoire: Some(false),
            ..Default::default()
        },
    )
    .await;
    for u in [prof, dir, cpe] {
        donner(&ent, etab, u, &["ia.utiliser", "ia.journal.lire"]).await;
    }
    let id = ent
        .ia_conversation_creer(etab, prof, "enseignant", None)
        .await
        .unwrap();
    ent.ia_conversation_poser(etab, prof, "enseignant", id, "aide")
        .await
        .unwrap();
    // La direction (même avec `ia.journal.lire`) et un collègue ne lisent pas, ne posent pas, n'effacent pas.
    for (u, role) in [(dir, "direction"), (cpe, "cpe"), (admin, "admin")] {
        assert!(est_introuvable(
            ent.ia_conversation_lire(etab, u, role, id).await
        ));
        assert!(est_introuvable(
            ent.ia_conversation_poser(etab, u, role, id, "aide").await
        ));
        assert!(est_introuvable(
            ent.ia_conversation_effacer(etab, u, role, id).await
        ));
        assert!(!ent
            .ia_conversation_lister(etab, u, role)
            .await
            .unwrap()
            .iter()
            .any(|c| c.id == id));
    }
    // Le propriétaire efface ; l'identifiant devient inconnu, messages en cascade.
    ent.ia_conversation_effacer(etab, prof, "enseignant", id)
        .await
        .unwrap();
    assert!(est_introuvable(
        ent.ia_conversation_lire(etab, prof, "enseignant", id).await
    ));
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_ia_message WHERE conversation_id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn formation_exigee_bloque_puis_debloque() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof) = (cast.etablissement_id, cast.admin.user_id, cast.prof.user_id);
    ouvrir(
        &ent,
        etab,
        admin,
        IaReglageModif {
            formation_obligatoire: Some(true),
            ..Default::default()
        },
    )
    .await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    let id = ent
        .ia_conversation_creer(etab, prof, "enseignant", None)
        .await
        .unwrap();
    let f = ent
        .ia_formation_lire(etab, prof, "enseignant")
        .await
        .unwrap();
    assert!(f.exigee && f.suivie_le.is_none() && !f.usage_permis());
    assert!(matches!(
        ent.ia_conversation_poser(etab, prof, "enseignant", id, "aide")
            .await,
        Err(EntDbError::Forbidden)
    ));
    let f = ent
        .ia_formation_suivie(etab, prof, "enseignant")
        .await
        .unwrap();
    assert!(f.usage_permis());
    // Idempotent : la première date est gardée.
    let f2 = ent
        .ia_formation_suivie(etab, prof, "enseignant")
        .await
        .unwrap();
    assert_eq!(f.suivie_le, f2.suivie_le);
    ent.ia_conversation_poser(etab, prof, "enseignant", id, "aide")
        .await
        .unwrap();
}

#[tokio::test]
async fn effacement_a_l_echeance() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof) = (cast.etablissement_id, cast.admin.user_id, cast.prof.user_id);
    ouvrir(
        &ent,
        etab,
        admin,
        IaReglageModif {
            formation_obligatoire: Some(false),
            conservation_jours: Some(7),
            ..Default::default()
        },
    )
    .await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    let id = ent
        .ia_conversation_creer(etab, prof, "enseignant", None)
        .await
        .unwrap();
    let jours: f64 = sqlx::query_scalar(
        "SELECT (EXTRACT(EPOCH FROM (effacer_apres - created_at)) / 86400)::float8 FROM ent_ia_conversation WHERE id = $1",
    )
    .bind(id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!((jours - 7.0).abs() < 0.01, "{jours}");
    // Échéance dépassée (par exemple après une restauration) : plus rendue, supprimée à l'accès suivant.
    sqlx::query(
        "UPDATE ent_ia_conversation SET effacer_apres = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(est_introuvable(
        ent.ia_conversation_lire(etab, prof, "enseignant", id).await
    ));
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ia_conversation WHERE id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0);
    // Conservation 0 : la conversation est échue dès sa création.
    ent.ia_parametrer(
        etab,
        admin,
        "admin",
        &IaReglageModif {
            conservation_jours: Some(0),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let id = ent
        .ia_conversation_creer(etab, prof, "enseignant", None)
        .await
        .unwrap();
    assert!(est_introuvable(
        ent.ia_conversation_lire(etab, prof, "enseignant", id).await
    ));
    assert_eq!(ent.ia_conversation_purger_echues(etab).await.unwrap(), 0);
}

#[tokio::test]
async fn eleve_hors_portee_coupe_circuit_famille() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof) = (cast.etablissement_id, cast.admin.user_id, cast.prof.user_id);
    ouvrir(
        &ent,
        etab,
        admin,
        IaReglageModif {
            formation_obligatoire: Some(false),
            ..Default::default()
        },
    )
    .await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    // Élève inexistant : même réponse qu'un élève hors portée.
    assert!(ent
        .ia_conversation_creer(etab, prof, "enseignant", Some(Uuid::new_v4()))
        .await
        .is_err());
    // Une famille n'a pas l'assistant dans ce lot (CH12), même avec le droit.
    donner(&ent, etab, cast.parent_lea.user_id, &["ia.utiliser"]).await;
    assert!(matches!(
        ent.ia_conversation_creer(etab, cast.parent_lea.user_id, "parent", None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Coupe-circuit : plus aucune conversation, refus neutre.
    let id = ent
        .ia_conversation_creer(etab, prof, "enseignant", None)
        .await
        .unwrap();
    ent.ia_desactiver(etab, admin, "admin").await.unwrap();
    assert!(matches!(
        ent.ia_conversation_poser(etab, prof, "enseignant", id, "aide")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.ia_conversation_lister(etab, prof, "enseignant").await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn preferences_typees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, admin, prof) = (cast.etablissement_id, cast.admin.user_id, cast.prof.user_id);
    ouvrir(&ent, etab, admin, IaReglageModif::default()).await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    use crate::ia_conversations::{LongueurIa, PreferencesIa, TonIa};
    assert_eq!(
        ent.ia_preferences_lire(etab, prof, "enseignant")
            .await
            .unwrap(),
        PreferencesIa::default()
    );
    let p = PreferencesIa {
        ton: TonIa::Formel,
        longueur: LongueurIa::Detaillee,
    };
    ent.ia_preferences_ecrire(etab, prof, "enseignant", p)
        .await
        .unwrap();
    assert_eq!(
        ent.ia_preferences_lire(etab, prof, "enseignant")
            .await
            .unwrap(),
        p
    );
    // Les préférences sont propres à la personne.
    assert_eq!(
        ent.ia_preferences_lire(etab, admin, "admin").await.unwrap(),
        PreferencesIa::default()
    );
}
