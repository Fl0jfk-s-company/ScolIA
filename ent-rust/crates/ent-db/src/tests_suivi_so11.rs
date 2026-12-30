//! Socle 36, lot SO11 (conservation). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::labo;

#[tokio::test]
async fn droit_durees_et_rien_n_est_echu_au_depart() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    // Sans le droit : refusé.
    assert!(matches!(
        ent.conservation_echeances(etab, dir, "direction").await,
        Err(EntDbError::Forbidden)
    ));
    donner(&ent, etab, dir, &["suivi.conservation.gerer"]).await;
    let d = ent
        .conservation_durees_lire(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(d.len(), 4);
    assert!(d.iter().all(|x| x.proposee));
    assert!(ent
        .conservation_duree_ecrire(etab, dir, "direction", "demande", 0)
        .await
        .is_err());
    ent.conservation_duree_ecrire(etab, dir, "direction", "demande", 6)
        .await
        .unwrap();
    let d = ent
        .conservation_durees_lire(etab, dir, "direction")
        .await
        .unwrap();
    assert!(d
        .iter()
        .any(|x| x.categorie == "demande" && x.mois == 6 && !x.proposee));
    // Rien d'échu sur une base neuve ; détruire un objet inconnu est refusé ; journal vide.
    assert!(ent
        .conservation_echeances(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .all(|e| e.categorie == "journal_acces" || e.nombre == 1));
    assert!(ent
        .conservation_detruire(
            etab,
            dir,
            "direction",
            "demande",
            Some(uuid::Uuid::new_v4())
        )
        .await
        .is_err());
    assert!(ent
        .conservation_detruire(etab, dir, "direction", "demande", None)
        .await
        .is_err());
    assert!(ent
        .conservation_journal(etab, dir, "direction")
        .await
        .unwrap()
        .is_empty());
    assert_eq!(ent.conservation_rejouer(etab).await.unwrap(), 0);
}

/// SOC-243 : une demande détruite revient avec une sauvegarde antérieure ; le rejeu la détruit de nouveau et remet la ligne du journal.
#[tokio::test]
async fn une_destruction_est_rejouee_apres_une_restauration() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    donner(&ent, etab, dir, &["suivi.conservation.gerer"]).await;
    let demande = uuid::Uuid::new_v4();
    let poser = async || {
        sqlx::query(
            "INSERT INTO ent_sui_demande (id, etablissement_id, eleve_id, demandeur_user_id, destinataire_type, le)
             VALUES ($1, $2, $3, $4, 'cpe', now() - interval '15 years')",
        )
        .bind(demande)
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .bind(cast.parent_lea.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO ent_sui_demande_suite (id, etablissement_id, demande_id, nature, par_user_id, le)
             VALUES (gen_random_uuid(), $1, $2, 'cloture', $3, now() - interval '15 years')",
        )
        .bind(etab)
        .bind(demande)
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    };
    let presentes = async || -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM ent_sui_demande WHERE id = $1), (SELECT count(*) FROM ent_sui_destruction WHERE objet_id = $1)",
        )
        .bind(demande)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    poser().await;
    ent.conservation_detruire(etab, dir, "direction", "demande", Some(demande))
        .await
        .unwrap();
    assert_eq!(presentes().await, (0, 1));
    // La base restaurée ignore la destruction : la demande est revenue, la ligne du journal a disparu.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_sui_destruction WHERE objet_id = $1")
        .bind(demande)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    poser().await;
    assert_eq!(presentes().await, (1, 0));
    let admin = PgEnt::from_pool(ent.pool_verif().clone());
    assert_eq!(
        admin
            .conservation_rejouer_registre(etab, false)
            .await
            .unwrap()
            .effacements,
        1,
        "compte seulement"
    );
    assert_eq!(presentes().await, (1, 0));
    admin
        .conservation_rejouer_registre(etab, true)
        .await
        .unwrap();
    assert_eq!(presentes().await, (0, 1));
    assert_eq!(
        admin
            .conservation_rejouer_registre(etab, false)
            .await
            .unwrap(),
        Default::default()
    );
}
