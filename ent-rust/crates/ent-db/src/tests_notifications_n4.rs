//! Socle 8, lot N4 (gabarits et langues) : le texte remis dans l'ENT suit la langue de la personne
//! (`ent_personne_preference.langue`), avec repli sur le français. Sans `ENT_DATABASE_URL`, ignoré.

use super::*;
use crate::ntf::catalogue::ABSENCE_CONSTATEE;
use crate::ntf::expedition::expedier_avis_dus;
use crate::tests_notifications_n1::{absence_appel, avis_de, basculer, distribuer, labo, publier};
use chrono::Duration;
use uuid::Uuid;

async fn titre_remis(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
    parent: Uuid,
    langue: Option<&str>,
) -> String {
    basculer(ent, etab, ABSENCE_CONSTATEE.code).await;
    let evt = publier(ent, absence_appel(etab, eleve)).await;
    distribuer(ent, etab).await;
    let a = &avis_de(ent, etab, evt.id).await[0];
    let personne: Uuid = sqlx::query_scalar(
        "SELECT personne_id FROM ent_ntf_destinataire WHERE etablissement_id = $1 AND avis_id = $2 AND compte_id = $3",
    )
    .bind(etab)
    .bind(a.id)
    .bind(parent)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_personne_preference (personne_id, etablissement_id, langue) VALUES ($1, $2, $3)
         ON CONFLICT (personne_id) DO UPDATE SET langue = EXCLUDED.langue",
    )
    .bind(personne)
    .bind(etab)
    .bind(langue)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    expedier_avis_dus(ent.pool(), etab, a.effet_le + Duration::minutes(21))
        .await
        .unwrap();
    sqlx::query_scalar(
        "SELECT titre FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2
            AND kind = 'absence_constatee' AND source_event_id = $3",
    )
    .bind(etab)
    .bind(parent)
    .bind(a.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// Une famille ukrainophone reçoit l'avis d'absence en ukrainien, avec la date localisée.
#[tokio::test]
async fn n4_l_ent_suit_la_langue_de_la_personne() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, eleve, parent) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.parent_lea.user_id,
    );
    let titre = titre_remis(&ent, etab, eleve, parent, Some("uk-UA")).await;
    assert!(titre.starts_with("Відсутність "), "{titre}");
}

/// Langue non livrée : français, sans erreur ni texte vide.
#[tokio::test]
async fn n4_langue_non_livree_retombe_sur_le_francais() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, eleve, parent) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.parent_lea.user_id,
    );
    let titre = titre_remis(&ent, etab, eleve, parent, Some("de")).await;
    assert!(titre.starts_with("Absence de "), "{titre}");
}
