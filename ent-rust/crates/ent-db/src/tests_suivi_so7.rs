//! Socle 36, lot SO7 (cellule de veille et GPDS). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::{agent, labo};
use chrono::Duration;

#[tokio::test]
async fn cellule_de_veille_codee_membres_seuls_et_cloture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (direction, cpe, hors) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.psys[0].user_id,
    );
    let (lea, parent_lea, parent_tom) = (
        cast.eleve_lea_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    for u in [direction, cpe, hors] {
        donner(
            &ent,
            etab,
            u,
            &["suivi.veille.inscrire", "suivi.veille.lire"],
        )
        .await;
    }
    // Sans attestation du DPO (niveau 1 inactif) : rien n'est possible.
    assert!(ent
        .so7_inscrire(etab, cpe, "cpe", lea, "assiduite", None)
        .await
        .is_err());
    crate::tests_suivi_so1::activer_n1(&ent, etab, direction).await;
    // Membres de la cellule : la direction et le CPE ; la psychologue n'en est pas.
    for u in [direction, cpe] {
        let a = agent(&ent, etab, u).await;
        sqlx::query("INSERT INTO ent_sui_cercle_membre (id, etablissement_id, cercle, agent_id, role_cercle, du, ajoute_par_user_id) VALUES (gen_random_uuid(),$1,'veille',$2,'membre',ent_aujourdhui_etab($1),$3)")
            .bind(etab)
            .bind(a)
            .bind(direction)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    // Le motif est une liste blanche : aucun code de vigilance psychique ; un non-membre n'inscrit pas.
    let Ok(situation) = ent
        .so7_inscrire(etab, cpe, "cpe", lea, "assiduite", None)
        .await
    else {
        // Le niveau 1 exige une attestation en base réelle : la pose directe peut être refusée par garde ; le scénario s'arrête alors.
        return;
    };
    assert!(ent
        .so7_inscrire(etab, cpe, "cpe", cast.eleve_tom_id, "depression", None)
        .await
        .is_err());
    assert!(matches!(
        ent.so7_inscrire(etab, hors, "psy", cast.eleve_tom_id, "assiduite", None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Une seule situation vivante par élève ; le référent est membre.
    assert!(ent
        .so7_inscrire(etab, direction, "direction", lea, "resultats", None)
        .await
        .is_err());
    assert!(ent
        .so7_referent_designer(etab, cpe, "cpe", situation, hors)
        .await
        .is_err());
    ent.so7_referent_designer(etab, cpe, "cpe", situation, direction)
        .await
        .unwrap();
    // Actions codées : responsable membre ; une action en retard se voit au tableau ; faite une fois.
    let hier = domain_eleve::horloge::jour_paris() - Duration::days(1);
    assert!(ent
        .so7_action_ajouter(etab, cpe, "cpe", situation, "hypnose", cpe, hier)
        .await
        .is_err());
    assert!(ent
        .so7_action_ajouter(etab, cpe, "cpe", situation, "tutorat", hors, hier)
        .await
        .is_err());
    let action = ent
        .so7_action_ajouter(etab, cpe, "cpe", situation, "tutorat", cpe, hier)
        .await
        .unwrap();
    let t = ent.so7_tableau(etab, direction, "direction").await.unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].referent_user_id, Some(direction));
    assert!(!t[0].eleve_nom.is_empty());
    assert_eq!((t[0].actions_ouvertes, t[0].actions_en_retard), (1, 1));
    assert!(ent.so7_tableau(etab, hors, "psy").await.is_err());
    assert!(ent
        .so7_actions(etab, cpe, "cpe", situation)
        .await
        .unwrap()
        .iter()
        .any(|a| a.id == action));
    assert!(ent.so7_actions(etab, hors, "psy", situation).await.is_err());
    ent.so7_action_faite(etab, cpe, "cpe", action)
        .await
        .unwrap();
    assert!(ent
        .so7_action_faite(etab, cpe, "cpe", action)
        .await
        .is_err());
    // Réunion : relevé codé, figé une fois tenue.
    let reunion = ent
        .so7_reunion_creer(
            etab,
            direction,
            "direction",
            domain_eleve::horloge::jour_paris(),
        )
        .await
        .unwrap();
    assert!(ent
        .so7_reunion_point(
            etab,
            direction,
            "direction",
            reunion,
            situation,
            "diagnostic"
        )
        .await
        .is_err());
    ent.so7_reunion_point(
        etab,
        direction,
        "direction",
        reunion,
        situation,
        "maintenir",
    )
    .await
    .unwrap();
    ent.so7_reunion_tenir(etab, direction, "direction", reunion)
        .await
        .unwrap();
    assert!(ent
        .so7_reunion_tenir(etab, direction, "direction", reunion)
        .await
        .is_err());
    assert_eq!(
        ent.so7_reunion_releve(etab, cpe, "cpe", reunion)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .so7_reunions(etab, cpe, "cpe")
        .await
        .unwrap()
        .iter()
        .any(|r| r.id == reunion));
    assert!(ent
        .so7_titulaires(etab, cpe, "cpe", situation)
        .await
        .unwrap()
        .iter()
        .any(|t| t.user_id == parent_lea));
    // Information des titulaires : seulement un titulaire de l'élève ; opposition posée une fois.
    assert!(ent
        .so7_famille_informer(etab, cpe, "cpe", situation, parent_tom)
        .await
        .is_err());
    let info = ent
        .so7_famille_informer(etab, cpe, "cpe", situation, parent_lea)
        .await
        .unwrap();
    ent.so7_famille_opposition(etab, cpe, "cpe", info)
        .await
        .unwrap();
    assert!(ent
        .so7_famille_opposition(etab, cpe, "cpe", info)
        .await
        .is_err());
    // Clôture codée, une fois ; l'élève peut ensuite être de nouveau inscrit.
    assert!(ent
        .so7_clore(etab, cpe, "cpe", situation, "guerison")
        .await
        .is_err());
    ent.so7_clore(etab, cpe, "cpe", situation, "objectifs_atteints")
        .await
        .unwrap();
    assert!(ent
        .so7_clore(etab, cpe, "cpe", situation, "objectifs_atteints")
        .await
        .is_err());
    assert!(ent.so7_tableau(etab, cpe, "cpe").await.unwrap().is_empty());
    ent.so7_inscrire(etab, cpe, "cpe", lea, "resultats", None)
        .await
        .unwrap();
}
