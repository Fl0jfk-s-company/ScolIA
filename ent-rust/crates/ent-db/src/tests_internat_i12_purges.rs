//! Socle 41, INT-237 et INT-219 : purge des données d'internat et honorabilité, contre la base locale de test (`labo`).

use super::tests_internat_i2::{banc, refus_de, Banc};
use super::*;
use crate::droits_repo::{Droit, RoleSaisie};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use ent_auth::{Action, Portee};
use ent_types::internat_pilotage::HonorabiliteSaisieDto;
use uuid::Uuid;

/// Assez loin pour que les nuits d'essai (2026) soient échues quelle que soit la durée réglée.
fn bien_plus_tard() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2045, 1, 15, 9, 0, 0).unwrap()
}

async fn appels(b: &Banc) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_internat_appel WHERE etablissement_id = $1")
        .bind(b.etab)
        .fetch_one(b.ent.pool_verif())
        .await
        .unwrap()
}

/// Rôle désigné (DPO) : ni la direction ni l'administrateur ne valident un lot sans qu'on le leur confie.
async fn designer(b: &Banc) -> Uuid {
    let droit = |action| Droit {
        action,
        portee: Portee::Etablissement,
        cibles: vec![],
    };
    let role = b
        .ent
        .creer_role_for_actor(
            b.etab,
            b.admin,
            "admin",
            RoleSaisie {
                nom: format!("DPO {}", &Uuid::new_v4().simple().to_string()[..6]),
                description: None,
                modele: None,
                droits: vec![
                    droit(Action::ConservationReglesValider),
                    droit(Action::ConservationLotsValider),
                ],
            },
        )
        .await
        .expect("rôle");
    b.ent
        .attribuer_role_for_actor(b.etab, b.admin, "admin", role.id, b.compta, None)
        .await
        .expect("attribution");
    b.compta
}

#[tokio::test]
async fn la_purge_attend_une_regle_validee_epargne_les_geles_et_reste_la_seule_a_effacer() {
    let Some(b) = banc().await else {
        return;
    };
    let dpo = designer(&b).await;
    let a = b.ouvrir("soir", "zone", Some(b.zone_a), 0).await.appel.id;
    b.point(a, b.a[0], "present", 1).await.unwrap();
    let z = b.ouvrir("soir", "zone", Some(b.zone_b), 2).await.appel.id;
    b.point(z, b.b[0], "present", 3).await.unwrap();

    // Sans règle validée : l'aperçu ne compte rien et rien ne se purge.
    let apercu = b
        .ent
        .internat_purges_apercu_a(b.etab, dpo, "personnel", bien_plus_tard())
        .await
        .unwrap();
    assert!(
        apercu.iter().all(|p| p.lignes == 0 && p.jusqu_au.is_none()),
        "{apercu:?}"
    );
    assert!(refus_de(
        &b.ent
            .internat_purger_a(b.etab, dpo, "personnel", "appels", bien_plus_tard())
            .await,
        "aucune règle"
    ));
    assert_eq!(appels(&b).await, 2);

    b.ent
        .charger_catalogue_conservation(b.etab, b.dir, "direction")
        .await
        .unwrap();
    b.ent
        .valider_regle_conservation(b.etab, dpo, "personnel", "vie.pratique")
        .await
        .unwrap();

    // Un élève gelé (contentieux) protège l'appel où il figure.
    sqlx::query(
        "INSERT INTO cons_gel (id, etablissement_id, objet_type, objet_id, motif, pose_origine, revue_le) \
         VALUES ($1, $2, 'eleve', $3, 'contentieux', 'systeme', '2046-01-01')",
    )
    .bind(Uuid::new_v4())
    .bind(b.etab)
    .bind(b.b[0])
    .execute(b.ent.pool_verif())
    .await
    .unwrap();

    // La suppression à la main reste refusée par la base.
    assert!(
        sqlx::query("DELETE FROM ent_internat_presence_fait WHERE etablissement_id = $1")
            .bind(b.etab)
            .execute(b.ent.pool_verif())
            .await
            .is_err()
    );
    // Même pendant une purge, une ligne ne se modifie pas : seule la suppression passe.
    let mut tx = b.ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.internat_purge', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(sqlx::query(
        "UPDATE ent_internat_presence_fait SET nuit = nuit WHERE etablissement_id = $1"
    )
    .bind(b.etab)
    .execute(&mut *tx)
    .await
    .is_err());
    tx.rollback().await.unwrap();
    // Le droit de valider un lot est exigé.
    assert!(matches!(
        b.ent
            .internat_purger_a(b.etab, b.cpe, "cpe", "appels", bien_plus_tard())
            .await,
        Err(EntDbError::Forbidden)
    ));

    let fait = b
        .ent
        .internat_purger_a(b.etab, dpo, "personnel", "appels", bien_plus_tard())
        .await
        .unwrap();
    assert!(fait.lignes > 0);
    let restants: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM ent_internat_appel WHERE etablissement_id = $1")
            .bind(b.etab)
            .fetch_all(b.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(restants, vec![z], "seul l'appel de l'élève gelé reste");
    let traces: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_internat_purge WHERE etablissement_id = $1")
            .bind(b.etab)
            .fetch_one(b.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(traces, 1);
    // Chaque catégorie s'exécute, même vide ; le journal des lectures suit sa propre règle.
    for c in ["liaison", "cas", "evenements", "absences_sorties"] {
        b.ent
            .internat_purger_a(b.etab, dpo, "personnel", c, bien_plus_tard())
            .await
            .unwrap_or_else(|e| panic!("{c} : {e:?}"));
    }
    b.ent
        .valider_regle_conservation(b.etab, dpo, "personnel", "acc.trace")
        .await
        .unwrap();
    b.ent
        .internat_purger_a(
            b.etab,
            dpo,
            "personnel",
            "journal_lectures",
            bien_plus_tard(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn l_honorabilite_ne_se_saisit_pas_soi_meme_et_chaque_lecture_est_journalisee() {
    let Some(b) = banc().await else {
        return;
    };
    let jour = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).unwrap();
    let t = Utc.with_ymd_and_hms(2026, 10, 1, 9, 0, 0).unwrap();
    let saisie = |user_id, echeance| HonorabiliteSaisieDto {
        user_id,
        statut: "valide".into(),
        verifie_le: jour(2026, 9, 1),
        echeance,
    };
    let dans_un_an = jour(2027, 9, 1);
    assert!(matches!(
        b.ent
            .honorabilite_enregistrer_a(b.etab, b.cpe, "cpe", &saisie(b.prof, dans_un_an), t)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(refus_de(
        &b.ent
            .honorabilite_enregistrer_a(b.etab, b.admin, "admin", &saisie(b.admin, dans_un_an), t)
            .await,
        "propre"
    ));
    assert!(refus_de(
        &b.ent
            .honorabilite_enregistrer_a(
                b.etab,
                b.admin,
                "admin",
                &saisie(b.prof, jour(2032, 1, 1)),
                t
            )
            .await,
        "cinq ans"
    ));
    b.ent
        .honorabilite_enregistrer_a(b.etab, b.admin, "admin", &saisie(b.prof, dans_un_an), t)
        .await
        .unwrap();
    let l = b
        .ent
        .honorabilite_lister_a(b.etab, b.admin, "admin", t)
        .await
        .unwrap();
    assert!(l.len() == 1 && l[0].user_id == b.prof && l[0].a_jour);
    let lectures: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_internat_honorabilite_lecture WHERE etablissement_id = $1",
    )
    .bind(b.etab)
    .fetch_one(b.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(lectures, 1);
}
