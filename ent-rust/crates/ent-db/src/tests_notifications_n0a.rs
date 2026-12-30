//! Socle 8, lot N0a (fuites) : un test par point. Chaque test ne regarde que ses propres
//! lignes (clé = `source_id` de la sanction ou de l'entrée créée ici), jamais « toute la base ».
//! Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast, sqlx::PgPool)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let mut ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    ent.install_mail_dry_run();
    let cast = ent.seed_labo_cast().await.expect("seed cast");
    let pool = sqlx::PgPool::connect(&url).await.expect("pool");
    Some((ent, cast, pool))
}

/// Inscrit un blâme pour Léa dans la brique discipline (enregistrement d'une sanction prononcée hors ScolIA,
/// socle 13 D13) et rend son identifiant. Depuis D14, l'ancienne table des sanctions n'existe plus.
async fn sanction_lea(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    let etab = cast.etablissement_id;
    let jour = ent.aujourdhui_etablissement(etab).await.expect("jour");
    ent.discipline_enregistrer_sanction_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        crate::discipline_d13::EnregistrerSanction {
            eleve_id: cast.eleve_lea_id,
            categorie: ent_discipline::CategorieSanction::Blame,
            autorite: ent_discipline::AutoriteExterne::Chef,
            decision_le: jour - chrono::Duration::days(1),
            service: None,
            duree_jours: None,
            debut: None,
            heures: None,
            sursis: ent_discipline::Sursis::Aucun,
            sursis_jours: None,
        },
    )
    .await
    .expect("sanction")
    .sanction_id
}

/// (a) + (b) : socle 13 D0, une sanction ne déclenche plus aucun SMS (l'information passe
/// par la procédure) ; s'il en restait un, il serait neutre et `sms.envoye` ne porterait ni
/// numéro ni texte ; (a) idem pour `mail.envoye` (ni adresse, ni objet).
#[tokio::test]
async fn n0a_sanction_sans_sms_et_evenements_sans_coordonnees() {
    let Some((ent, cast, pool)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    // N0b : le SMS de sanction relit `peut_voir_vs` ; un autre test peut l'avoir retiré au parent
    // de Léa dans le jeu partagé : on le remet à l'état de référence avant de prononcer.
    sqlx::query("UPDATE ent_eleve_lien SET peut_voir_vs = true WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(cast.etablissement_id)
        .bind(cast.eleve_lea_id)
        .execute(&pool)
        .await
        .expect("droit de référence");
    let san = sanction_lea(&ent, &cast).await;

    let sms: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, to_phone, body FROM ent_sms_outbox
          WHERE etablissement_id=$1 AND source_aggregate='sanction' AND source_id=$2",
    )
    .bind(cast.etablissement_id)
    .bind(san)
    .fetch_all(&pool)
    .await
    .expect("sms");
    assert!(
        sms.is_empty(),
        "D0 : une sanction ne produit plus de SMS famille : {sms:?}"
    );
    for (id, tel, corps) in &sms {
        assert!(
            corps.starts_with("Vie scolaire : une information concernant "),
            "{corps}"
        );
        assert!(corps.ends_with("vous attend sur ScolIA."), "{corps}");
        for interdit in ["retenue", "Retenue", "sanction", "Potter", "min", "45"] {
            assert!(
                !corps.contains(interdit),
                "SMS non neutre ({interdit}) : {corps}"
            );
        }
        let ev: Vec<(serde_json::Value,)> = sqlx::query_as(
            "SELECT payload FROM ent_metier_event
              WHERE etablissement_id=$1 AND type='sms.envoye' AND aggregate_id=$2",
        )
        .bind(cast.etablissement_id)
        .bind(id)
        .fetch_all(&pool)
        .await
        .expect("ev");
        assert_eq!(ev.len(), 1, "un événement sms.envoye par envoi");
        let texte = ev[0].0.to_string();
        assert!(
            !texte.contains(tel.as_str()),
            "numéro dans l'événement : {texte}"
        );
        assert!(ev[0].0.get("to").is_none());
    }

    // Courriers de la même sanction : événement sans adresse ni objet.
    let mails: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, to_email, subject FROM ent_mail_outbox
          WHERE etablissement_id=$1 AND source_aggregate='sanction' AND source_id=$2",
    )
    .bind(cast.etablissement_id)
    .bind(san)
    .fetch_all(&pool)
    .await
    .expect("mails");
    for (id, adresse, objet) in &mails {
        let ev: Vec<(serde_json::Value,)> = sqlx::query_as(
            "SELECT payload FROM ent_metier_event
              WHERE etablissement_id=$1 AND type='mail.envoye' AND aggregate_id=$2",
        )
        .bind(cast.etablissement_id)
        .bind(id)
        .fetch_all(&pool)
        .await
        .expect("ev");
        assert_eq!(ev.len(), 1);
        let texte = ev[0].0.to_string();
        assert!(
            !texte.contains(adresse.as_str()),
            "adresse dans l'événement : {texte}"
        );
        assert!(!texte.contains(objet.as_str()) || objet.is_empty());
        assert!(ev[0].0.get("to").is_none() && ev[0].0.get("subject").is_none());
    }
}

// (c) retiré (socle 36, SO0, DSOC-02) : le courrier d'orientation ne part plus par courriel du tout (route 410).

/// (h) : `/mails` et `/sms` ne sont lisibles qu'avec `notifications.gerer` (direction/admin) :
/// ni l'accueil (administratif), ni le CPE, ni les autres personnels.
#[tokio::test]
async fn n0a_journaux_envois_reserves_a_notifications_gerer() {
    let Some((ent, cast, _)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = cast.etablissement_id;
    for role in [
        "administratif",
        "cpe",
        "prof",
        "compta",
        "infirmerie",
        "psy",
        "parent",
    ] {
        assert!(
            ent.list_mails_recents_for_actor(etab, role, 5)
                .await
                .is_err(),
            "mails {role}"
        );
        assert!(
            ent.list_sms_recents_for_actor(etab, role, 5).await.is_err(),
            "sms {role}"
        );
    }
    for role in ["direction", "admin"] {
        assert!(
            ent.list_mails_recents_for_actor(etab, role, 5)
                .await
                .is_ok(),
            "mails {role}"
        );
        assert!(
            ent.list_sms_recents_for_actor(etab, role, 5).await.is_ok(),
            "sms {role}"
        );
    }
}
