//! Socle 6, lots P8 et P9 : vœux, scénarios, publication prévisionnelle, service dû, état de service signé, rémunération
//! indicative des missions, pièces d'un contrôle (PRS-51, PRS-126 à PRS-132). Migration 7022.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::documents_signature::HorodatageAucun;
use crate::documents_signature_signer::ContexteSignature;
use crate::ref_commun::Acteur;
use crate::tests_personnels_p8::{
    agent_de, est_conflit, est_interdit, est_introuvable, est_invalide, Cadre,
};
use chrono::Duration;
use ent_types::personnels_missions::{NommerMissionBody, PerimetreMissionDto};
use ent_types::personnels_prevision::*;
use uuid::Uuid;
use webauthn_authenticator_rs::prelude::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

async fn compte_de(c: &Cadre, agent: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT p.user_id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(c.etab)
    .bind(agent)
    .fetch_one(c.ent.pool())
    .await
    .expect("compte de l'agent")
}

/// `c.prof` coordonne les mathématiques, sans autre droit.
async fn coordonner_maths(c: &Cadre) -> Uuid {
    let agent = agent_de(&c.ent, c.etab, c.prof).await;
    c.ent
        .nommer_mission_for_actor(
            c.etab,
            c.dir,
            "direction",
            &NommerMissionBody {
                type_code: Some("coordinateur_discipline".into()),
                agent_id: agent,
                perimetres: vec![PerimetreMissionDto {
                    nature: "discipline".into(),
                    cible_id: None,
                    discipline_code: Some("maths".into()),
                }],
                annee_id: Some(c.annee),
                du: Some(c.jour),
                ..Default::default()
            },
        )
        .await
        .expect("nomination")
        .id
}

async fn avis(c: &Cadre, user: Uuid, titre: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND titre = $3")
        .bind(c.etab)
        .bind(user)
        .bind(titre)
        .fetch_one(c.ent.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn voeux_ouverts_deposes_et_lus_par_qui_de_droit() {
    let Some(c) = Cadre::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let a_user = compte_de(&c, c.a).await;
    let ouvrir = OuvrirCampagneBody {
        ouverte_du: c.jour,
        ouverte_au: c.jour + Duration::days(10),
        consigne: Some("Avant le conseil".into()),
    };
    let voeu = DeposerVoeuxBody {
        options: Some("Latin".into()),
        heures_sup_acceptees: Some(2.0),
        ..Default::default()
    };
    assert!(
        c.ent
            .deposer_voeux_for_actor(c.etab, a_user, c.suivante, &voeu)
            .await
            .is_err(),
        "aucune campagne"
    );
    let e = c
        .ent
        .voeux_ouvrir_campagne_for_actor(c.etab, c.prof, "prof", c.suivante, &ouvrir)
        .await
        .unwrap_err();
    assert!(est_interdit(&e));
    assert!(
        c.ent
            .voeux_ouvrir_campagne_for_actor(c.etab, c.dir, "direction", c.suivante, &ouvrir)
            .await
            .unwrap()
            .ouverte
    );

    let miens = c.ent.mes_voeux_for_actor(c.etab, a_user).await.unwrap();
    assert_eq!(miens.campagnes.len(), 1);
    assert!(miens.disciplines.is_empty() && !miens.matieres.is_empty());
    assert!(est_invalide(
        &c.ent
            .deposer_voeux_for_actor(c.etab, a_user, c.suivante, &DeposerVoeuxBody::default())
            .await
            .unwrap_err()
    ));
    let etranger = DeposerVoeuxBody {
        matiere_ids: vec![Uuid::new_v4()],
        ..Default::default()
    };
    assert!(c
        .ent
        .deposer_voeux_for_actor(c.etab, a_user, c.suivante, &etranger)
        .await
        .is_err());
    c.ent
        .deposer_voeux_for_actor(c.etab, a_user, c.suivante, &voeu)
        .await
        .unwrap();
    // Redéposer remplace.
    let voeu = DeposerVoeuxBody {
        matiere_ids: vec![miens.matieres[0].id],
        ..voeu
    };
    c.ent
        .deposer_voeux_for_actor(c.etab, a_user, c.suivante, &voeu)
        .await
        .unwrap();

    let vus = c
        .ent
        .voeux_for_actor(c.etab, c.dir, "direction", c.suivante)
        .await
        .unwrap();
    assert_eq!(vus.voeux.len(), 1);
    assert!(vus.peut_ouvrir && vus.voeux[0].matieres.len() == 1);
    assert!(vus.sans_reponse.iter().all(|r| r.id != c.a));
    // Un collègue ne lit rien ; nommé coordinateur, il lit sa discipline sans pouvoir ouvrir la campagne.
    assert!(est_interdit(
        &c.ent
            .voeux_for_actor(c.etab, c.prof, "prof", c.suivante)
            .await
            .unwrap_err()
    ));
    coordonner_maths(&c).await;
    let vus = c
        .ent
        .voeux_for_actor(c.etab, c.prof, "prof", c.suivante)
        .await
        .unwrap();
    assert_eq!(
        vus.voeux.iter().map(|v| v.agent_id).collect::<Vec<_>>(),
        vec![c.a]
    );
    assert!(!vus.peut_ouvrir);
    assert_eq!(
        c.ent
            .mes_voeux_for_actor(c.etab, c.prof)
            .await
            .unwrap()
            .disciplines,
        vec!["maths".to_string()]
    );

    // Campagne passée : plus de dépôt.
    sqlx::query(
        "UPDATE ent_voeu_campagne SET ouverte_du = $2, ouverte_au = $2 WHERE etablissement_id = $1",
    )
    .bind(c.etab)
    .bind(c.jour - Duration::days(1))
    .execute(c.ent.pool())
    .await
    .unwrap();
    assert!(est_conflit(
        &c.ent
            .deposer_voeux_for_actor(c.etab, a_user, c.suivante, &voeu)
            .await
            .unwrap_err()
    ));
}

#[tokio::test]
async fn scenario_propose_arbitre_puis_publie_et_change() {
    let Some(c) = Cadre::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let a_user = compte_de(&c, c.a).await;
    let vide = c
        .ent
        .publier_prevision_for_actor(c.etab, c.dir, "direction", c.suivante)
        .await
        .unwrap_err();
    assert!(est_conflit(&vide), "rien à publier");
    c.ent
        .reconduire_repartition_for_actor(c.etab, c.dir, "direction", &c.corps())
        .await
        .unwrap();

    // Le coordinateur ne propose que pour sa discipline, et la direction arbitre avec un motif.
    let mut b = CreerScenarioBody {
        nom: "Maths".into(),
        discipline_code: Some("maths".into()),
        ..Default::default()
    };
    assert!(est_interdit(
        &c.ent
            .scenario_creer_for_actor(c.etab, c.prof, "prof", c.suivante, &b)
            .await
            .unwrap_err()
    ));
    coordonner_maths(&c).await;
    b.discipline_code = Some("histoire".into());
    assert!(c
        .ent
        .scenario_creer_for_actor(c.etab, c.prof, "prof", c.suivante, &b)
        .await
        .is_err());
    b.discipline_code = Some("maths".into());
    let p = c
        .ent
        .scenario_creer_for_actor(c.etab, c.prof, "prof", c.suivante, &b)
        .await
        .unwrap();
    let d = c
        .ent
        .scenario_for_actor(c.etab, c.prof, "prof", p)
        .await
        .unwrap();
    assert_eq!(
        d.lignes
            .iter()
            .map(|l| l.matiere.as_str())
            .collect::<Vec<_>>(),
        ["Maths"]
    );
    let vus = c
        .ent
        .scenarios_for_actor(c.etab, c.dir, "direction", c.suivante)
        .await
        .unwrap();
    assert!(
        vus.arbitre && vus.scenarios.is_empty(),
        "un brouillon de coordinateur reste à lui"
    );
    c.ent
        .scenario_proposer_for_actor(c.etab, c.prof, "prof", p)
        .await
        .unwrap();
    let non = ArbitrerScenarioBody {
        retenir: false,
        motif: None,
    };
    assert!(est_interdit(
        &c.ent
            .scenario_arbitrer_for_actor(c.etab, c.prof, "prof", p, &non)
            .await
            .unwrap_err()
    ));
    assert!(est_invalide(
        &c.ent
            .scenario_arbitrer_for_actor(c.etab, c.dir, "direction", p, &non)
            .await
            .unwrap_err()
    ));
    let non = ArbitrerScenarioBody {
        retenir: false,
        motif: Some("Quota".into()),
    };
    c.ent
        .scenario_arbitrer_for_actor(c.etab, c.dir, "direction", p, &non)
        .await
        .unwrap();
    assert_eq!(
        avis(
            &c,
            c.prof,
            "Votre proposition de répartition n'est pas retenue"
        )
        .await,
        1
    );

    // Scénario de la direction : le service vacant d'histoire va à A. Rien ne bouge avant l'arbitrage.
    let b = CreerScenarioBody {
        nom: "Hypothèse 1".into(),
        ..Default::default()
    };
    let s = c
        .ent
        .scenario_creer_for_actor(c.etab, c.dir, "direction", c.suivante, &b)
        .await
        .unwrap();
    assert!(est_introuvable(
        &c.ent
            .scenario_for_actor(c.etab, c.prof, "prof", s)
            .await
            .unwrap_err()
    ));
    let d = c
        .ent
        .scenario_for_actor(c.etab, c.dir, "direction", s)
        .await
        .unwrap();
    assert_eq!(d.lignes.len(), 3);
    let histoire = d.lignes.iter().find(|l| l.matiere == "Histoire").unwrap();
    assert!(histoire.agent_id.is_none());
    let ligne = |agent_id| ModifierScenarioBody {
        lignes: vec![LigneScenarioBody {
            service_id: histoire.service_id,
            agent_id,
            heures_hebdo: Some(3.0),
        }],
    };
    assert!(
        c.ent
            .scenario_modifier_for_actor(c.etab, c.dir, "direction", s, &ligne(Some(c.b)))
            .await
            .is_err(),
        "B est parti"
    );
    c.ent
        .scenario_modifier_for_actor(c.etab, c.dir, "direction", s, &ligne(Some(c.a)))
        .await
        .unwrap();
    let titulaires = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_service_intervenant i JOIN ent_service_enseignement s ON s.id = i.service_id
              WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND i.agent_id = $3 AND i.annule_le IS NULL",
        )
        .bind(c.etab)
        .bind(c.suivante)
        .bind(c.a)
        .fetch_one(c.ent.pool())
        .await
        .unwrap()
    };
    assert_eq!(titulaires().await, 1);
    let oui = ArbitrerScenarioBody {
        retenir: true,
        motif: None,
    };
    let r = c
        .ent
        .scenario_arbitrer_for_actor(c.etab, c.dir, "direction", s, &oui)
        .await
        .unwrap();
    assert_eq!(
        (r.titulaires_poses, r.titulaires_retires, r.inchanges),
        (1, 0, 2)
    );
    assert_eq!(titulaires().await, 2);
    assert!(est_conflit(
        &c.ent
            .scenario_arbitrer_for_actor(c.etab, c.dir, "direction", s, &oui)
            .await
            .unwrap_err()
    ));

    // Publication : l'enseignant lit ses cours, aucun service ne s'ouvre (donc aucun élève), et un changement se signale.
    assert!(c
        .ent
        .ma_prevision_for_actor(c.etab, a_user)
        .await
        .unwrap()
        .is_empty());
    assert!(est_interdit(
        &c.ent
            .publier_prevision_for_actor(c.etab, c.prof, "prof", c.suivante)
            .await
            .unwrap_err()
    ));
    assert_eq!(
        c.ent
            .publier_prevision_for_actor(c.etab, c.dir, "direction", c.suivante)
            .await
            .unwrap()
            .enseignants,
        1
    );
    assert_eq!(
        avis(&c, a_user, "Votre service prévisionnel est publié").await,
        1
    );
    let m = c
        .ent
        .ma_prevision_for_actor(c.etab, a_user)
        .await
        .unwrap()
        .remove(0);
    assert_eq!((m.cours.len(), m.heures), (2, 6.0));
    assert!(m.cours.iter().all(|x| x.changement == "inchange"));
    assert!(c
        .ent
        .ma_prevision_for_actor(c.etab, c.prof)
        .await
        .unwrap()
        .iter()
        .all(|p| p.cours.is_empty()));
    let ouverts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_service_enseignement WHERE etablissement_id = $1 AND annee_id = $2 AND etat <> 'prevu'")
            .bind(c.etab)
            .bind(c.suivante)
            .fetch_one(c.ent.pool())
            .await
            .unwrap();
    assert_eq!(ouverts, 0);
    let s2 = c
        .ent
        .scenario_creer_for_actor(
            c.etab,
            c.dir,
            "direction",
            c.suivante,
            &CreerScenarioBody {
                nom: "Hypothèse 2".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    c.ent
        .scenario_modifier_for_actor(c.etab, c.dir, "direction", s2, &ligne(None))
        .await
        .unwrap();
    let r = c
        .ent
        .scenario_arbitrer_for_actor(c.etab, c.dir, "direction", s2, &oui)
        .await
        .unwrap();
    assert_eq!((r.titulaires_poses, r.titulaires_retires), (0, 1));
    assert_eq!(
        avis(&c, a_user, "Votre service prévisionnel a changé").await,
        1
    );
    let m = c
        .ent
        .ma_prevision_for_actor(c.etab, a_user)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(
        m.cours.iter().filter(|x| x.changement == "retire").count(),
        1
    );
    assert_eq!(m.heures, 3.0);
}

#[tokio::test]
async fn service_du_calcule_puis_signe_avec_reserve() {
    let Some(c) = Cadre::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let a_user = compte_de(&c, c.a).await;
    agent_de(&c.ent, c.etab, c.dir).await;
    let dir = Acteur {
        etablissement_id: c.etab,
        user_id: c.dir,
        role: "direction",
    };
    let agent = Acteur {
        etablissement_id: c.etab,
        user_id: a_user,
        role: "prof",
    };
    let autre = Acteur {
        etablissement_id: c.etab,
        user_id: c.prof,
        role: "prof",
    };
    let ctx = ContexteSignature {
        moteur: crate::tests_stages_convention::moteur(),
        horodatage: &HorodatageAucun,
    };

    let mut b = ServiceDuBody {
        obligation_hebdo: 4.5,
        composantes: vec![
            ComposanteServiceDto {
                nature: "decharge".into(),
                libelle: "Laboratoire".into(),
                heures: 1.0,
            },
            ComposanteServiceDto {
                nature: "ponderation".into(),
                libelle: "Cycle terminal".into(),
                heures: 1.0,
            },
        ],
    };
    assert!(est_interdit(
        &c.ent
            .service_du_modifier_for_actor(c.etab, a_user, "prof", c.annee, c.a, &b)
            .await
            .unwrap_err()
    ));
    let d = c
        .ent
        .service_du_modifier_for_actor(c.etab, c.dir, "direction", c.annee, c.a, &b)
        .await
        .unwrap();
    assert_eq!(
        (
            d.du_ici,
            d.attribuees,
            d.comptees,
            d.ecart,
            d.heures_sup_annee
        ),
        (Some(3.5), 3.0, 4.0, Some(0.5), 0.5)
    );
    assert!(est_interdit(
        &c.ent
            .services_dus_for_actor(c.etab, c.prof, "prof", c.annee)
            .await
            .unwrap_err()
    ));
    let mien = c.ent.mon_service_for_actor(c.etab, a_user).await.unwrap();
    assert!(mien
        .iter()
        .any(|m| m.annee_id == c.annee && m.service.ecart == Some(0.5)));

    assert!(est_interdit(
        &c.ent
            .etat_service_preparer_for_actor(&agent, c.annee, c.a, &ctx)
            .await
            .unwrap_err()
    ));
    let e = c
        .ent
        .etat_service_preparer_for_actor(&dir, c.annee, c.a, &ctx)
        .await
        .unwrap();
    assert_eq!(
        (e.version, e.statut.as_str(), e.depasse),
        (1, "a_signer", false)
    );
    assert!(
        est_conflit(
            &c.ent
                .etat_service_preparer_for_actor(&dir, c.annee, c.a, &ctx)
                .await
                .unwrap_err()
        ),
        "à jour"
    );
    assert_eq!(
        avis(&c, a_user, "Votre état de service est à signer").await,
        1
    );

    // L'agent et la gestion lisent le document ; un collègue ignore jusqu'à son existence.
    assert!(c
        .ent
        .etat_service_pdf_for_actor(&agent, e.id)
        .await
        .unwrap()
        .starts_with(b"%PDF"));
    assert!(est_introuvable(
        &c.ent
            .etat_service_pdf_for_actor(&autre, e.id)
            .await
            .unwrap_err()
    ));
    let r = ReservesBody {
        reserves: "Je conteste la décharge.".into(),
    };
    assert!(
        c.ent
            .etat_service_reserves_for_actor(&dir, e.id, &r)
            .await
            .is_err(),
        "réserve de l'agent seulement"
    );
    c.ent
        .etat_service_reserves_for_actor(&agent, e.id, &r)
        .await
        .unwrap();
    assert!(
        est_conflit(
            &c.ent
                .etat_service_reserves_for_actor(&agent, e.id, &r)
                .await
                .unwrap_err()
        ),
        "une seule fois"
    );

    // L'agent signe, puis la direction.
    assert!(
        c.ent.etat_service_defi_for_actor(&dir, e.id).await.is_err(),
        "l'agent d'abord"
    );
    for (qui, apres) in [(&agent, "a_contresigner"), (&dir, "signe")] {
        let origine = url::Url::parse("http://localhost:3000").unwrap();
        let mut cle = WebauthnAuthenticator::new(SoftPasskey::new(true));
        let (jeton, options) = c
            .ent
            .passkey_register_start_for_actor(c.etab, qui.user_id)
            .await
            .expect("enrôlement");
        let reg = cle
            .do_registration(origine.clone(), serde_json::from_value(options).unwrap())
            .unwrap();
        c.ent
            .passkey_register_finish_for_actor(
                c.etab,
                qui.user_id,
                &jeton,
                &reg,
                Some("Clé".into()),
            )
            .await
            .expect("clé");
        let defi = c
            .ent
            .etat_service_defi_for_actor(qui, e.id)
            .await
            .expect("défi");
        let preuve = cle
            .do_authentication(
                origine,
                serde_json::from_value(defi.options.clone()).unwrap(),
            )
            .unwrap();
        c.ent
            .etat_service_signer_for_actor(qui, e.id, defi.defi_id, &preuve, &ctx)
            .await
            .expect("signature");
        let m = c.ent.mon_service_for_actor(c.etab, a_user).await.unwrap();
        let etat = m
            .into_iter()
            .find(|m| m.annee_id == c.annee)
            .unwrap()
            .service
            .etat
            .unwrap();
        assert_eq!(etat.statut, apres);
        assert_eq!(etat.reserves.as_deref(), Some("Je conteste la décharge."));
    }

    // Le service change : la version signée reste, une nouvelle se prépare.
    b.composantes.clear();
    let d = c
        .ent
        .service_du_modifier_for_actor(c.etab, c.dir, "direction", c.annee, c.a, &b)
        .await
        .unwrap();
    assert!(d.etat.unwrap().depasse);
    let e2 = c
        .ent
        .etat_service_preparer_for_actor(&dir, c.annee, c.a, &ctx)
        .await
        .unwrap();
    assert_eq!((e2.version, e2.statut.as_str()), (2, "a_signer"));
    assert!(
        c.ent.etat_service_pdf_for_actor(&agent, e.id).await.is_ok(),
        "la version signée reste lisible"
    );
    let gele = sqlx::query("UPDATE ent_etat_service SET contenu = '{}'::jsonb WHERE id = $1")
        .bind(e.id)
        .execute(c.ent.pool())
        .await;
    assert!(gele.is_err(), "une version est figée");
}

#[tokio::test]
async fn remuneration_indicative_et_pieces_d_un_controle() {
    let Some(c) = Cadre::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let mission = coordonner_maths(&c).await;
    let q = c
        .ent
        .qualite_personnels_for_actor(c.etab, c.dir, "direction")
        .await
        .unwrap();
    assert_eq!((q.services_vacants, q.classes_sans_pp), (1, 1));
    let b = RemunerationMissionBody {
        nature: Some("hse".into()),
        volume: Some(12.0),
        unite: Some("heures".into()),
    };
    assert!(est_interdit(
        &c.ent
            .mission_remuneration_for_actor(c.etab, c.prof, "prof", mission, &b)
            .await
            .unwrap_err()
    ));
    let faux = RemunerationMissionBody {
        nature: Some("prime".into()),
        ..Default::default()
    };
    assert!(est_invalide(
        &c.ent
            .mission_remuneration_for_actor(c.etab, c.dir, "direction", mission, &faux)
            .await
            .unwrap_err()
    ));
    assert!(est_introuvable(
        &c.ent
            .mission_remuneration_for_actor(c.etab, c.dir, "direction", Uuid::new_v4(), &b)
            .await
            .unwrap_err()
    ));
    let x = c
        .ent
        .exporter_missions_remunerees_for_actor(c.etab, c.dir, "direction", c.annee)
        .await
        .unwrap();
    assert_eq!(x.lignes, 0, "sans nature saisie, rien à transmettre");
    c.ent
        .mission_remuneration_for_actor(c.etab, c.dir, "direction", mission, &b)
        .await
        .unwrap();
    let x = c
        .ent
        .exporter_missions_remunerees_for_actor(c.etab, c.dir, "direction", c.annee)
        .await
        .unwrap();
    assert_eq!(x.lignes, 1);

    for piece in ["personnels", "structure", "emplois_du_temps"] {
        assert!(est_interdit(
            &c.ent
                .exporter_dossier_controle_for_actor(c.etab, c.prof, "prof", piece)
                .await
                .unwrap_err()
        ));
        let x = c
            .ent
            .exporter_dossier_controle_for_actor(c.etab, c.dir, "direction", piece)
            .await
            .unwrap();
        assert!(
            !String::from_utf8_lossy(&x.contenu).contains("@ent.local"),
            "{piece} : aucune coordonnée"
        );
        assert_eq!(x.lignes > 0, piece != "emplois_du_temps", "{piece}");
    }
    assert!(c
        .ent
        .exporter_dossier_controle_for_actor(c.etab, c.dir, "direction", "paie")
        .await
        .is_err());
}
