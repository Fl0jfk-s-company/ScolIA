//! Socle 28, lot MS9 : incidents, maintenances, exercices de restauration, avis d'absence non partis. Base locale (feature `labo`).

use super::*;
use crate::tests_notifications_n1::{absence_appel, avis_de, distribuer, labo, publier};
use chrono::{Datelike, Duration, NaiveDateTime};
use ent_types::mise_en_service::AttesterPrerequis;
use uuid::Uuid;

fn interdit<T>(r: &Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

/// Compte de plateforme d'essai.
async fn operateur(ent: &PgEnt, role: &str) -> Uuid {
    let le = chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    let email = format!("{}@exemple.invalid", Uuid::new_v4().simple());
    ent.ajouter_operateur_plateforme(&email, role, le, true)
        .await
        .unwrap()
        .user_id
}

/// Le labo n'inscrit pas ses établissements au registre de la plateforme.
async fn inscrire(ent: &PgEnt, etab: Uuid) {
    sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, 'École d''essai') ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(format!("etat-{}", &etab.simple().to_string()[..10]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

/// Prochain dimanche à dix heures, à trois jours au moins : hors des cours.
async fn dimanche(ent: &PgEnt) -> NaiveDateTime {
    let ici: NaiveDateTime = sqlx::query_scalar("SELECT now() AT TIME ZONE 'Europe/Paris'")
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let mut j = ici.date() + Duration::days(3);
    while j.weekday() != chrono::Weekday::Sun {
        j += Duration::days(1);
    }
    j.and_hms_opt(10, 0, 0).unwrap()
}

#[tokio::test]
async fn incident_suivi_clos_et_vu_des_seuls_etablissements_touches() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (_, autre) = labo().await.unwrap();
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    inscrire(&ent, etab).await;
    let titre = format!("Documents lents {}", Uuid::new_v4().simple());
    let ouvrir = |composant: &'static str, gravite: &'static str, texte: &'static str| {
        let (ent, titre) = (&ent, titre.clone());
        async move {
            ent.plateforme_incident_ouvrir(&titre, composant, gravite, texte, &[etab])
                .await
        }
    };
    assert!(ouvrir("cantine", "panne", "Nous cherchons la cause.")
        .await
        .is_err());
    assert!(ouvrir("documents", "grave", "Nous cherchons la cause.")
        .await
        .is_err());
    assert!(ouvrir("documents", "panne", "ok").await.is_err());

    // Sans abonné ni référent, la direction reçoit le courriel ; un abonné la remplace.
    let (id, n) = ouvrir("documents", "panne", "Nous cherchons la cause.")
        .await
        .unwrap();
    assert!(n >= 1, "la direction est prévenue");
    assert!(interdit(
        &ent.alerte_service_regler(etab, prof, "prof", true).await
    ));
    ent.alerte_service_regler(etab, dir, "direction", true)
        .await
        .unwrap();
    ent.alerte_service_regler(etab, dir, "direction", true)
        .await
        .unwrap();
    let (second, n) = ouvrir("web", "information", "Une seconde information.")
        .await
        .unwrap();
    assert_eq!(n, 1, "un seul abonné");

    ent.plateforme_incident_point(id, "La cause est trouvée.")
        .await
        .unwrap();
    let v = ent.etat_service(etab, prof, "prof").await.unwrap();
    let i = v
        .en_cours
        .iter()
        .find(|i| i.id == id)
        .expect("incident en cours");
    assert_eq!(
        i.points
            .iter()
            .map(|p| p.texte.as_str())
            .collect::<Vec<_>>(),
        ["Nous cherchons la cause.", "La cause est trouvée."]
    );
    assert!(
        !v.peut_alerter && !v.alerte && v.avis.is_none(),
        "un professeur ne voit pas les avis non partis"
    );
    let b = ent.bandeau_service(etab).await.unwrap().expect("bandeau");
    assert!(
        b.panne && b.titre.contains(&titre),
        "la panne passe avant l'information : {}",
        b.titre
    );
    let v = ent.etat_service(etab, dir, "direction").await.unwrap();
    assert!(v.peut_alerter && v.alerte && v.avis.is_some());

    // L'autre établissement et la page publique n'en savent rien.
    let ailleurs = ent
        .etat_service(autre.etablissement_id, autre.direction.user_id, "direction")
        .await
        .unwrap();
    assert!(!ailleurs.en_cours.iter().any(|i| i.id == id) && !ailleurs.alerte);
    assert!(!ent.plateforme_page_etat().await.unwrap().contains(&titre));

    // Clore demande un compte rendu ; un incident clos ne reçoit plus de point et ne se clôt pas deux fois.
    assert!(ent
        .plateforme_incident_clore(id, "court", false)
        .await
        .is_err());
    ent.plateforme_incident_clore(id, "Un disque plein : la place est surveillée.", true)
        .await
        .unwrap();
    ent.plateforme_incident_clore(second, "Information terminée ce matin.", false)
        .await
        .unwrap();
    assert!(ent
        .plateforme_incident_clore(id, "Un disque plein : la place est surveillée.", true)
        .await
        .is_err());
    assert!(ent
        .plateforme_incident_point(id, "Encore un mot.")
        .await
        .is_err());
    let v = ent.etat_service(etab, dir, "direction").await.unwrap();
    assert!(!v.en_cours.iter().any(|i| i.id == id));
    assert!(v
        .passes
        .iter()
        .find(|i| i.id == id)
        .is_some_and(|i| i.donnees_touchees && i.fin_le.is_some()));
    ent.alerte_service_regler(etab, dir, "direction", false)
        .await
        .unwrap();
    assert!(
        !ent.etat_service(etab, dir, "direction")
            .await
            .unwrap()
            .alerte
    );
}

#[tokio::test]
async fn maintenance_annoncee_a_temps_et_hors_des_cours() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let debut = dimanche(&ent).await;
    let texte = format!("Mise à jour {}", Uuid::new_v4().simple());
    let mercredi = debut + Duration::days(3);
    assert!(
        ent.plateforme_maintenance_annoncer(&texte, mercredi, mercredi + Duration::hours(1), false)
            .await
            .is_err(),
        "pendant les cours"
    );
    assert!(
        ent.plateforme_maintenance_annoncer(&texte, debut, debut + Duration::hours(25), true)
            .await
            .is_err(),
        "24 heures au plus"
    );
    assert!(ent
        .plateforme_maintenance_annoncer(&texte, debut, debut - Duration::hours(1), true)
        .await
        .is_err());
    let (id, _) = ent
        .plateforme_maintenance_annoncer(&texte, debut, debut + Duration::hours(1), false)
        .await
        .unwrap();
    let vue = |v: &ent_types::etat_service::EtatService| v.maintenances.iter().any(|m| m.id == id);
    let lire = || ent.etat_service(cast.etablissement_id, cast.prof.user_id, "prof");
    assert!(vue(&lire().await.unwrap()));
    assert!(ent.plateforme_page_etat().await.unwrap().contains(&texte));
    ent.plateforme_maintenance_annuler(id).await.unwrap();
    assert!(ent.plateforme_maintenance_annuler(id).await.is_err());
    assert!(!vue(&lire().await.unwrap()));
}

#[tokio::test]
async fn exercice_de_restauration_consigne_par_l_exploitation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = ent.jour_etablissement(etab).await.unwrap();
    let constat = "Base restaurée à J-1, comptages identiques.";
    let (op, support, equipe) = (
        operateur(&ent, "operateur").await,
        operateur(&ent, "support").await,
        operateur(&ent, "equipe").await,
    );
    for qui in [support, equipe, Uuid::new_v4()] {
        assert!(ent
            .plateforme_exercice_pra(qui, jour, "restauration", true, 45, constat)
            .await
            .is_err());
    }
    assert!(ent
        .plateforme_exercice_pra(
            op,
            jour + Duration::days(2),
            "restauration",
            true,
            45,
            constat
        )
        .await
        .is_err());
    assert!(ent
        .plateforme_exercice_pra(op, jour, "autre", true, 45, constat)
        .await
        .is_err());
    assert!(ent
        .plateforme_exercice_pra(op, jour, "restauration", true, 0, constat)
        .await
        .is_err());
    ent.plateforme_exercice_pra(
        op,
        jour - Duration::days(1),
        "restauration",
        true,
        45,
        constat,
    )
    .await
    .unwrap();
    // La porte des données réelles le constate ; l'établissement ne peut pas l'attester lui-même.
    let v = ent.mise_en_service(etab, dir, "direction").await.unwrap();
    let p = v
        .portes
        .iter()
        .flat_map(|p| &p.prerequis)
        .find(|p| p.code.contains("restauration"))
        .expect("point « restauration »");
    assert_eq!(p.etat, "verifie");
    let b = AttesterPrerequis {
        rempli: false,
        deroger: false,
        reference: None,
    };
    assert!(ent
        .prerequis_declarer(etab, dir, "direction", &p.code, &b)
        .await
        .is_err());
    // Un opérateur désactivé ne consigne plus rien.
    ent.desactiver_operateur_plateforme(op).await.unwrap();
    assert!(ent
        .plateforme_exercice_pra(op, jour, "restauration", true, 45, constat)
        .await
        .is_err());
}

#[tokio::test]
async fn un_avis_d_absence_non_parti_se_voit_le_jour_meme() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (_, autre) = labo().await.unwrap();
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_lea_id);
    let evt = publier(&ent, absence_appel(etab, eleve)).await;
    distribuer(&ent, etab).await;
    let a = avis_de(&ent, etab, evt.id).await;
    assert_eq!(a.len(), 1);
    let avis = |e: Uuid, qui: Uuid, role: &'static str| {
        let ent = &ent;
        async move {
            ent.etat_service(e, qui, role)
                .await
                .unwrap()
                .avis
                .expect("avis suivis")
        }
    };
    let cpe = cast.cpe.user_id;
    assert_eq!(
        avis(etab, cpe, "cpe").await.total,
        0,
        "le délai de confirmation court encore"
    );

    // La file est en panne : confirmé depuis une heure, toujours planifié.
    for sql in [
        "UPDATE ent_ntf_avis SET confirme_apres = now() - interval '1 hour' WHERE etablissement_id = $1 AND id = $2",
        "UPDATE ent_ntf_remise r SET planifiee_pour = now() - interval '1 hour' FROM ent_ntf_destinataire d
          WHERE d.id = r.destinataire_id AND r.etablissement_id = $1 AND d.avis_id = $2",
    ] {
        sqlx::query(sql).bind(etab).bind(a[0].id).execute(ent.pool_verif()).await.unwrap();
    }
    let v = avis(etab, cpe, "cpe").await;
    assert_eq!(
        (v.total, v.avis_du_jour, v.eleves[0].eleve_id),
        (1, 1, eleve)
    );
    assert_eq!(
        avis(autre.etablissement_id, autre.cpe.user_id, "cpe")
            .await
            .total,
        0
    );
    let s = ent.plateforme_surveiller().await.unwrap();
    let s = s
        .iter()
        .find(|s| s.etab == etab)
        .expect("établissement surveillé");
    assert_eq!((s.avis_du_jour, s.avis_non_partis), (1, 1));
    assert!(s.envois_en_retard >= 1);

    // Un envoi transmis hors de l'ENT suffit : la famille n'est plus à appeler.
    sqlx::query(
        "UPDATE ent_ntf_remise r SET statut = 'transmise', transmise_le = now() FROM ent_ntf_destinataire d
          WHERE d.id = r.destinataire_id AND r.etablissement_id = $1 AND d.avis_id = $2 AND r.canal <> 'inapp'",
    )
    .bind(etab)
    .bind(a[0].id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis(etab, cpe, "cpe").await.total, 0);
    // L'envoi échoue à nouveau : la famille revient dans la liste, jusqu'à ce qu'elle soit jointe au téléphone (MSE-133).
    sqlx::query(
        "UPDATE ent_ntf_remise r SET statut = 'planifiee', transmise_le = NULL FROM ent_ntf_destinataire d
          WHERE d.id = r.destinataire_id AND r.etablissement_id = $1 AND d.avis_id = $2 AND r.canal <> 'inapp'",
    )
    .bind(etab)
    .bind(a[0].id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    for (issue, total) in [("ne_repond_pas", 1), ("joint", 0)] {
        sqlx::query("INSERT INTO ent_asd_contact (id, etablissement_id, eleve_id, canal, issue, auteur_user_id) VALUES ($1,$2,$3,'telephone',$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(issue)
            .bind(cpe)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        assert_eq!(avis(etab, cpe, "cpe").await.total, total, "{issue}");
    }
}
