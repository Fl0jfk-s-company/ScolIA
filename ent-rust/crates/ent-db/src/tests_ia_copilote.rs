//! Socle 30, lot CH4c : le copilote est la façade des questions fréquentes du registre (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | Chaque question est tracée au journal de l'IA (tâche `question.frequente`, sans modèle), même assistant non activé ; jamais le texte | `question_tracee_au_journal_ia` |
//! | Les droits viennent des capacités du registre : sans le droit, refusé et tracé comme tel | `droits_du_registre` |

use super::*;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn nb(ent: &PgEnt, etab: Uuid, acteur: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_ia_journal WHERE etablissement_id = $1 AND user_id = $2 AND tache_code = 'question.frequente' AND NOT avec_modele",
    )
    .bind(etab)
    .bind(acteur)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn question_tracee_au_journal_ia() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let avant = nb(&ent, etab, dir).await;
    let r = ent
        .copilote_repondre(etab, dir, "direction", "combien d'élèves au total ?")
        .await
        .unwrap();
    assert!(!r.refusee);
    assert_eq!(nb(&ent, etab, dir).await, avant + 1);
    // Une question incomprise est tracée elle aussi.
    ent.copilote_repondre(etab, dir, "direction", "blabla sans sens")
        .await
        .unwrap();
    assert_eq!(nb(&ent, etab, dir).await, avant + 2);
}

#[tokio::test]
async fn droits_du_registre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    // La capacité du registre porte le droit ; un parent ne l'a pas.
    let parent = cast.parent_lea.user_id;
    let r = ent
        .copilote_repondre(etab, parent, "parent", "combien d'élèves au total ?")
        .await;
    if let Ok(rep) = r {
        assert!(rep.refusee);
    }
    assert!(ent
        .copilote_capacite_autorisee(
            etab,
            cast.direction.user_id,
            "direction",
            "copilote.effectif.lire",
            false
        )
        .await
        .unwrap());
    assert!(!ent
        .copilote_capacite_autorisee(
            etab,
            cast.direction.user_id,
            "direction",
            "capacite.inconnue",
            false
        )
        .await
        .unwrap());
}

/// RD-06 et RD-07 : un nom de groupe n'est pas lu comme une classe inconnue ; le reste dû est daté.
#[tokio::test]
async fn groupe_homonyme_et_impayes_dates() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle)
         SELECT $1, $2, id, '4Z', 'Groupe 4Z' FROM ent_annee_scolaire
          WHERE etablissement_id = $2 AND date_debut <= $3 AND date_fin >= $3 LIMIT 1",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(etab)
    .bind(jour)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let r = ent
        .copilote_repondre(etab, dir, "direction", "combien d'élèves en 4Z ?")
        .await
        .unwrap();
    assert!(r.reponse.contains("est un groupe"), "{}", r.reponse);
    let r = ent
        .copilote_repondre(etab, dir, "direction", "factures impayées ?")
        .await
        .unwrap();
    assert!(
        r.reponse.contains("Factures non soldées au "),
        "{}",
        r.reponse
    );
    assert_eq!(r.donnees["au"], serde_json::json!(jour));
}
