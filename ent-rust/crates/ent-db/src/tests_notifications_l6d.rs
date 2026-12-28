//! Socle 8, lots N13, N5, N6 et N8 : journal, preuve, durées et purge, garde-fous avant envoi, rappels du fournisseur,
//! relance des non-lus par SMS. Sans `ENT_DATABASE_URL`, les scénarios sont ignorés. Aucun envoi externe.

use super::*;
use crate::notifications::ConfigExpedition;
use crate::ntf::catalogue::ABSENCE_CONSTATEE;
use crate::ntf::expedition::{expedier_avis_dus, relancer_non_lus};
use crate::ntf::pilotage::{ntf_purger, Conservation, FiltreJournal, ReglageBudget};
use crate::ntf::retours::{Rappel, TypeRetour};
use crate::tests_notifications_n1::{absence_appel, avis_de, basculer, distribuer, labo, publier};
use chrono::{DateTime, Duration, TimeZone, Utc};
use uuid::Uuid;

fn midi() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 14, 11, 0, 0).unwrap()
}

/// Absence remise au parent (téléphone posé), `premier_remis_le` deux heures avant midi.
async fn absence(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    let (etab, eleve, parent) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.parent_lea.user_id,
    );
    sqlx::query("UPDATE ent_user SET telephone = '+33612345678' WHERE id = $1")
        .bind(parent)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    basculer(ent, etab, ABSENCE_CONSTATEE.code).await;
    let evt = publier(ent, absence_appel(etab, eleve)).await;
    distribuer(ent, etab).await;
    let a = &avis_de(ent, etab, evt.id).await[0];
    expedier_avis_dus(ent.pool(), etab, a.confirme_apres + Duration::minutes(1))
        .await
        .unwrap();
    sqlx::query("UPDATE ent_ntf_destinataire SET premier_remis_le = $3 WHERE etablissement_id = $1 AND avis_id = $2 AND premier_remis_le IS NOT NULL")
        .bind(etab)
        .bind(a.id)
        .bind(midi() - Duration::hours(2))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    a.id
}

async fn compter(ent: &PgEnt, sql: &str, etab: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn l6d_journal_preuve_durees_et_purge() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, dir_role) = (cast.direction.user_id, cast.direction.role.as_str());
    let (cpe, cpe_role) = (cast.cpe.user_id, cast.cpe.role.as_str());
    let (prof, prof_role) = (cast.prof.user_id, cast.prof.role.as_str());
    let avis = absence(&ent, &cast).await;

    let filtre = FiltreJournal {
        avis_id: Some(avis),
        ..Default::default()
    };
    assert!(ent
        .ntf_journal_for_actor(etab, prof, prof_role, filtre.clone())
        .await
        .is_err());
    assert!(ent
        .ntf_journal_for_actor(etab, cpe, cpe_role, filtre.clone())
        .await
        .is_err());
    let journal = ent
        .ntf_journal_for_actor(etab, dir, dir_role, filtre.clone())
        .await
        .unwrap();
    assert!(
        journal
            .iter()
            .any(|l| l.canal.as_deref() == Some("inapp") && l.statut == "remise"),
        "{journal:?}"
    );
    assert!(journal.iter().all(|l| l
        .destination
        .as_deref()
        .is_none_or(|d| !d.contains("612345678"))));
    assert!(ent
        .ntf_preuve_for_actor(etab, dir, dir_role, FiltreJournal::default())
        .await
        .is_err());
    let preuve = ent
        .ntf_preuve_for_actor(etab, dir, dir_role, filtre)
        .await
        .unwrap();
    assert_eq!(preuve.empreinte.len(), 64);
    assert!(!preuve.lignes.is_empty() && !preuve.legende.is_empty());
    ent.ntf_registre_for_actor(etab, dir, dir_role)
        .await
        .unwrap();
    ent.ntf_bruit_for_actor(etab, dir, dir_role).await.unwrap();

    // Durées : rien ne se purge sans validation ; bornes refusées.
    assert!(ent.ntf_purger_for_actor(etab, dir, dir_role).await.is_err());
    let mut c = Conservation {
        purge_active: true,
        texte_jours: 5,
        ..Conservation::default()
    };
    assert!(ent
        .ntf_regler_conservation_for_actor(etab, dir, dir_role, c.clone())
        .await
        .is_err());
    c.texte_jours = 30;
    assert!(ent
        .ntf_regler_conservation_for_actor(etab, cpe, cpe_role, c.clone())
        .await
        .is_err());
    let regle = ent
        .ntf_regler_conservation_for_actor(etab, dir, dir_role, c)
        .await
        .unwrap();
    assert!(regle.purge_active && regle.validee_le.is_some());

    // Un avis gelé n'est pas touché.
    let dans_trois_ans = Utc::now() + Duration::days(1100);
    ent.ntf_geler_purge_for_actor(
        etab,
        dir,
        dir_role,
        avis,
        "contentieux en cours",
        (dans_trois_ans + Duration::days(30)).date_naive(),
    )
    .await
    .unwrap();
    ntf_purger(ent.pool(), etab, None, dans_trois_ans)
        .await
        .unwrap();
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_ntf_avis WHERE etablissement_id = $1",
            etab
        )
        .await,
        1
    );
    let effaces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND source_event_id = $2 AND corps LIKE 'Texte effacé%'",
    )
    .bind(etab)
    .bind(avis)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(effaces, 0, "le texte d'un avis gelé reste");
    let gels = ent
        .ntf_gels_purge_for_actor(etab, dir, dir_role)
        .await
        .unwrap();
    ent.ntf_lever_gel_purge_for_actor(etab, dir, dir_role, gels[0].id)
        .await
        .unwrap();

    // Après la durée des textes : texte effacé ; après celle des traces : avis supprimé.
    let b = ntf_purger(ent.pool(), etab, None, Utc::now() + Duration::days(800))
        .await
        .unwrap();
    assert!(b.textes_effaces > 0 && b.avis_supprimes >= 1, "{b:?}");
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_ntf_avis WHERE etablissement_id = $1",
            etab
        )
        .await,
        0
    );
}

#[tokio::test]
async fn l6d_relance_sms_garde_fous_et_rappels() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, dir_role) = (cast.direction.user_id, cast.direction.role.as_str());
    let (cpe, cpe_role) = (cast.cpe.user_id, cast.cpe.role.as_str());
    absence(&ent, &cast).await;
    sqlx::query("UPDATE ent_ntf_parametre SET sms_u2_actif = true WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    // La relance confie un SMS à l'envoi (simulé), une seule fois.
    assert!(relancer_non_lus(ent.pool(), etab, midi()).await.unwrap() >= 1);
    assert_eq!(relancer_non_lus(ent.pool(), etab, midi()).await.unwrap(), 0);
    let relances = "SELECT count(*) FROM ent_notification_envoi WHERE etablissement_id = $1 AND canal = 'sms' AND cle_dedup LIKE '%:escalade'";
    assert!(compter(&ent, relances, etab).await >= 1);

    // STOP reçu : le numéro s'oppose ; le SMS est listé pour la vie scolaire et se traite.
    let stop = Rappel::SmsRecu {
        reference: "in-1",
        expediteur: "+33612345678",
        texte: "STOP",
    };
    ent.ntf_appliquer_rappel(etab, stop).await.unwrap();
    let recus = ent
        .ntf_sms_entrants_for_actor(etab, cpe, cpe_role)
        .await
        .unwrap();
    assert_eq!(recus.len(), 1);
    assert!(!recus[0].expediteur.contains("612345678"));
    ent.ntf_traiter_sms_entrant_for_actor(etab, cpe, cpe_role, recus[0].id)
        .await
        .unwrap();
    assert!(ent
        .ntf_traiter_sms_entrant_for_actor(etab, cpe, cpe_role, recus[0].id)
        .await
        .is_err());
    // Accusé d'une référence inconnue : sans effet, sans erreur.
    let inconnu = Rappel::Accuse {
        canal: "sms",
        reference: "inconnu",
        type_retour: TypeRetour::Remis,
    };
    ent.ntf_appliquer_rappel(etab, inconnu).await.unwrap();

    // Canal suspendu et budget : réglables par la direction seulement.
    assert!(ent
        .ntf_suspendre_canal_for_actor(etab, cpe, cpe_role, "sms", true)
        .await
        .is_err());
    ent.ntf_suspendre_canal_for_actor(etab, dir, dir_role, "sms", true)
        .await
        .unwrap();
    let budget = ent
        .ntf_regler_budget_for_actor(
            etab,
            dir,
            dir_role,
            ReglageBudget {
                sms_mensuel: Some(100),
                reserve_pct: 10,
                alerte_pct: 80,
            },
        )
        .await
        .unwrap();
    assert_eq!(budget.suspendus, vec!["sms".to_string()]);
    let exp = ent.expediteur(ConfigExpedition {
        etablissement: Some(etab),
        ..ConfigExpedition::default()
    });
    exp.expedier(midi()).await.unwrap();
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_sms_outbox WHERE etablissement_id = $1",
            etab
        )
        .await,
        0
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_notification_envoi WHERE etablissement_id = $1 AND canal = 'sms' AND statut IN ('envoye', 'simule')", etab).await,
        0
    );

    ent.ntf_a_prevenir_for_actor(etab, cpe, cpe_role)
        .await
        .unwrap();
    ent.ntf_bilan_matin_for_actor(etab, cpe, cpe_role)
        .await
        .unwrap();
}
