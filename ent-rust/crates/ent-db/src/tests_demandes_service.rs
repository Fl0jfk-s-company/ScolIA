//! Mise en service du module Demandes : ouverture par défaut, dépôt, réponse avec fichier, clôture, avis et registre
//! santé et sécurité, contre la base locale de test (feature `labo`).

use crate::demandes::*;
use crate::demandes_service::{FichierJoint, NATURE_RSST};
use crate::tests_demandes::{depot, labo, monde};
use uuid::Uuid;

const PDF: &[u8] = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF";

#[tokio::test]
async fn t_ouverture_par_defaut_puis_parcours_complet() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let ouvertes = ent.ouvrir_demandes_defaut(m.etab).await.expect("ouverture");
    assert_eq!(
        ouvertes,
        crate::demandes_catalogue::toutes_les_natures().count()
    );
    assert_eq!(ent.ouvrir_demandes_defaut(m.etab).await.expect("rejeu"), 0);
    let dir = &m.direction;
    let c = ent
        .catalogue_for_actor(m.etab, m.prof.user, "prof")
        .await
        .expect("guichet");
    assert!(
        c.natures.iter().any(|n| n.code == NATURE_RSST),
        "le registre est proposé au personnel"
    );

    // Fiche santé et sécurité : refusée sans signature, déposée signée, lisible au registre.
    let champ = |code: &str, v: Valeur| ValeurSaisie {
        champ: code.into(),
        rang: 0,
        valeur: v,
    };
    let mut d = depot(NATURE_RSST);
    d.valeurs = vec![
        champ(
            "date_constat",
            Valeur::Date(chrono::NaiveDate::from_ymd_opt(2026, 3, 2).unwrap()),
        ),
        champ("lieu", Valeur::Texte("Gymnase".into())),
    ];
    let src = ent
        .sources_demandes_for_actor(m.etab, m.prof.user, "prof", Some(&d))
        .await
        .unwrap();
    assert!(ent
        .deposer_demande_for_actor(m.etab, m.prof.user, "prof", &src, d.clone())
        .await
        .is_err());
    d.valeurs.push(champ("signe", Valeur::Bool(true)));
    let e = ent
        .deposer_demande_for_actor(m.etab, m.prof.user, "prof", &src, d)
        .await
        .expect("dépôt");
    let registre = ent
        .registre_sst_for_actor(m.etab, m.prof.user, "prof")
        .await
        .expect("registre");
    assert_eq!(registre.len(), 1);
    assert_eq!(registre[0].lieu.as_deref(), Some("Gymnase"));
    assert!(ent
        .registre_sst_for_actor(m.etab, m.parent.user, "parent")
        .await
        .is_err());

    // La direction répond avec un fichier puis termine ; le demandeur lit tout et télécharge.
    let srcd = ent
        .sources_demandes_for_actor(m.etab, dir.user, "direction", None)
        .await
        .unwrap();
    let joint = FichierJoint {
        nom: "mesures.pdf".into(),
        mime: "application/pdf".into(),
        contenu: PDF.to_vec(),
    };
    ent.repondre_demande_for_actor(
        m.etab,
        dir.user,
        "direction",
        &srcd,
        e.id,
        "Dalle remplacée.",
        false,
        vec![joint],
    )
    .await
    .expect("réponse");
    ent.repondre_demande_for_actor(
        m.etab,
        dir.user,
        "direction",
        &srcd,
        e.id,
        "Note interne",
        true,
        vec![],
    )
    .await
    .expect("note");
    // Demande tenue par un autre agent : la clôture est refusée et son message ne part pas.
    let tenir = |agent: bool| {
        sqlx::query(
            "UPDATE ent_dem_demande SET version = version + 1, statut = CASE WHEN $4 THEN 'prise' ELSE 'deposee' END,
                    attribuee_le = CASE WHEN $4 THEN now() END,
                    attribuee_a_agent_id = CASE WHEN $4 THEN (SELECT id FROM ent_agent WHERE etablissement_id = $1 AND personne_id = $3 LIMIT 1) END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(m.etab)
        .bind(e.id)
        .bind(m.prof.personne)
        .bind(agent)
        .execute(ent.pool_verif())
    };
    tenir(true).await.expect("prise par un autre");
    let refus = ent
        .cloturer_demande_for_actor(
            m.etab,
            dir.user,
            "direction",
            &srcd,
            e.id,
            e.version + 1,
            Issue::Traitee,
            Some("Terminé.".into()),
            vec![],
        )
        .await;
    assert!(matches!(refus, Err(RefusDemande::Interdit)), "{refus:?}");
    let envoyes = ent
        .messages_for_actor(m.etab, dir.user, "direction", &srcd, e.id)
        .await
        .unwrap();
    assert!(
        envoyes
            .iter()
            .all(|x| x.texte.as_deref() != Some("Terminé.")),
        "aucun message sans clôture"
    );
    tenir(false).await.expect("remise en file");
    ent.cloturer_demande_for_actor(
        m.etab,
        dir.user,
        "direction",
        &srcd,
        e.id,
        e.version + 2,
        Issue::Traitee,
        None,
        vec![],
    )
    .await
    .expect("clôture");
    // Le registre n'affiche que les mesures saisies pour lui, jamais la réponse privée.
    assert_eq!(
        ent.registre_sst_for_actor(m.etab, m.prof.user, "prof")
            .await
            .unwrap()[0]
            .mesures,
        None
    );
    ent.noter_mesures_registre_for_actor(
        m.etab,
        dir.user,
        "direction",
        &srcd,
        e.id,
        "Dalle remplacée.",
    )
    .await
    .expect("mesures");
    let srcp = ent
        .sources_demandes_for_actor(m.etab, m.prof.user, "prof", None)
        .await
        .unwrap();
    assert!(ent
        .noter_mesures_registre_for_actor(m.etab, m.prof.user, "prof", &srcp, e.id, "x")
        .await
        .is_err());
    let messages = ent
        .messages_for_actor(m.etab, m.prof.user, "prof", &srcp, e.id)
        .await
        .unwrap();
    assert_eq!(messages.len(), 1, "la note interne reste au service");
    let fichiers = ent
        .fichiers_demande_for_actor(m.etab, m.prof.user, "prof", &srcp, e.id)
        .await
        .unwrap();
    assert_eq!(fichiers.len(), 1);
    assert_eq!(
        ent.registre_sst_for_actor(m.etab, m.prof.user, "prof")
            .await
            .unwrap()[0]
            .mesures
            .as_deref(),
        Some("Dalle remplacée.")
    );
    // Sans réglage, un collègue ne lit pas le nom ; la direction et l'agent le lisent. Activé, tout le personnel le lit.
    let nom = |l: Vec<crate::demandes_service::LigneRegistre>| l[0].agent.clone();
    assert_eq!(
        nom(ent
            .registre_sst_for_actor(m.etab, m.cpe.user, "cpe")
            .await
            .unwrap()),
        "Nom non affiché"
    );
    assert_ne!(
        nom(ent
            .registre_sst_for_actor(m.etab, m.prof.user, "prof")
            .await
            .unwrap()),
        "Nom non affiché"
    );
    assert_ne!(
        nom(ent
            .registre_sst_for_actor(m.etab, dir.user, "direction")
            .await
            .unwrap()),
        "Nom non affiché"
    );
    ent.regler_registre_for_actor(m.etab, dir.user, "direction", true, 60, false)
        .await
        .expect("réglage");
    assert_ne!(
        nom(ent
            .registre_sst_for_actor(m.etab, m.cpe.user, "cpe")
            .await
            .unwrap()),
        "Nom non affiché"
    );
    // La durée choisie vaut aussi pour les fiches déjà closes.
    ent.regler_registre_for_actor(m.etab, dir.user, "direction", true, 240, false)
        .await
        .expect("réglage");
    let (vingt_ans,): (bool,) = sqlx::query_as(
        "SELECT conservation_jusqu_au > (clos_le + interval '19 years')::date FROM ent_dem_demande WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(m.etab)
    .bind(e.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(vingt_ans, "la conservation suit le réglage");
    // Raccourcir la conservation au point d'effacer une fiche ancienne demande une confirmation.
    sqlx::query("UPDATE ent_dem_demande SET clos_le = now() - interval '3 years', version = version + 1 WHERE etablissement_id = $1 AND id = $2")
        .bind(m.etab)
        .bind(e.id)
        .execute(ent.pool_verif())
        .await
        .expect("fiche ancienne");
    assert_eq!(
        ent.effet_conservation_registre_for_actor(m.etab, dir.user, "direction", 12)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.effet_conservation_registre_for_actor(m.etab, dir.user, "direction", 60)
            .await
            .unwrap(),
        0
    );
    assert!(ent
        .regler_registre_for_actor(m.etab, dir.user, "direction", true, 12, false)
        .await
        .is_err());
    sqlx::query(
        "INSERT INTO ent_dem_consultation (id, etablissement_id, demande_id, consulte_file_id, question, echeance, demandee_par_personne_id)
         SELECT $3, etablissement_id, id, file_id, 'Situation de la personne', DATE '2026-03-02', $4
           FROM ent_dem_demande WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(m.etab)
    .bind(e.id)
    .bind(Uuid::new_v4())
    .bind(m.direction.personne)
    .execute(ent.pool_verif())
    .await
    .expect("consultation");
    sqlx::query(
        "INSERT INTO ent_dem_personne_visee (id, etablissement_id, demande_id, personne_id, designee_par_personne_id)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(m.etab)
    .bind(e.id)
    .bind(m.cpe.personne)
    .bind(m.direction.personne)
    .execute(ent.pool_verif())
    .await
    .expect("personne visée");
    // La purge n'efface rien avant l'échéance, puis efface messages, fichiers et mesures.
    assert_eq!(
        ent.purger_demandes_echues(m.etab)
            .await
            .expect("purge")
            .purgees,
        0
    );
    sqlx::query("UPDATE ent_dem_demande SET conservation_jusqu_au = DATE '2000-01-01', version = version + 1 WHERE etablissement_id = $1 AND id = $2")
        .bind(m.etab)
        .bind(e.id)
        .execute(ent.pool_verif())
        .await
        .expect("échéance");
    assert_eq!(
        ent.purger_demandes_echues(m.etab)
            .await
            .expect("purge")
            .purgees,
        1
    );
    let (reste,): (i64,) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM ent_dem_fichier WHERE demande_id = $1) + (SELECT count(*) FROM ent_dem_sst_fiche WHERE demande_id = $1)
              + (SELECT count(*) FROM ent_dem_message WHERE demande_id = $1 AND texte <> 'Message effacé.')
              + (SELECT count(*) FROM ent_dem_consultation WHERE demande_id = $1 AND question <> 'Question effacée.')
              + (SELECT count(*) FROM ent_dem_personne_visee WHERE demande_id = $1)",
    )
    .bind(e.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(reste, 0);
    assert!(
        ent.registre_sst_for_actor(m.etab, dir.user, "direction")
            .await
            .unwrap()
            .is_empty(),
        "une fiche effacée quitte le registre"
    );
    // Un tiers ne voit rien.
    let autre = ent
        .sources_demandes_for_actor(m.etab, Uuid::new_v4(), "prof", None)
        .await
        .unwrap();
    assert!(ent
        .fichiers_demande_for_actor(m.etab, Uuid::new_v4(), "prof", &autre, e.id)
        .await
        .is_err());

    // Des avis ont été posés pour le service (dépôt) et pour le demandeur (réponse, clôture).
    let (avis,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind LIKE 'demandes.%'")
        .bind(m.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(avis >= 2, "{avis}");

    let r = ent
        .reglages_demandes_for_actor(m.etab, dir.user, "direction")
        .await
        .expect("réglages");
    assert!(r.natures.iter().all(|n| n.actif));
    assert!(!r.services.is_empty() && !r.agents.is_empty());
}
