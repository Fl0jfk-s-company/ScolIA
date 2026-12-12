//! Socle 6, lot P9 : exports CSV des personnels (PRS-113). Aucune migration.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//!
//! * liste des personnels, services, répartition : contenu, BOM, minimisation (identité restreinte masquée) ;
//! * injection de formule neutralisée ; export tracé sans contenu ;
//! * droits (`personnels.gerer`, `services.gerer`) ; cloisonnement par établissement.

use super::*;
use domain_eleve::DomainError;
use ent_types::personnels_services::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-P9-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str, nom: &str) -> Uuid {
    let email = format!("p9-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(&email, MDP, Some(nom), etab, role)
        .await
        .expect("compte")
        .id
}

async fn agent_de(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(ent.pool())
    .await
    .expect("agent du compte")
}

fn texte(e: &crate::personnels_export::ExportCsv) -> String {
    String::from_utf8(e.contenu.clone()).expect("UTF-8")
}

#[tokio::test]
async fn exports_contenu_minimisation_trace_et_droits() {
    let Some(ent) = connecter().await else {
        eprintln!("skip P9: ENT_DATABASE_URL");
        return;
    };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction", "Direction P9").await;
    let prof = compte(&ent, etab, "prof", "Prof P9").await;
    let prof_u = compte(&ent, etab, "prof", "Dupont Camille").await;
    let discret_u = compte(&ent, etab, "prof", "Secret Alex").await;
    let formule_u = compte(&ent, etab, "prof", "Piege").await;
    let a = agent_de(&ent, etab, prof_u).await;
    let discret = agent_de(&ent, etab, discret_u).await;
    let formule = agent_de(&ent, etab, formule_u).await;
    sqlx::query("UPDATE ent_agent SET identite_restreinte = true, identite_restreinte_motif = 'menace' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(discret)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_personne SET nom = '=SOMME(A1)' WHERE etablissement_id = $1 AND id = (SELECT personne_id FROM ent_agent WHERE etablissement_id = $1 AND id = $2)")
        .bind(etab)
        .bind(formule)
        .execute(ent.pool())
        .await
        .unwrap();
    // Liste des personnels.
    let e = ent
        .exporter_agents_for_actor(etab, dir, "direction", &[])
        .await
        .unwrap();
    let t = texte(&e);
    assert!(t.starts_with("\u{feff}agent_id,civilite,nom,prenom"));
    assert!(t.contains(&a.to_string()));
    assert!(t.contains("Dupont"));
    assert!(!t.contains("Secret"), "identité restreinte masquée");
    assert!(t.contains("Identité restreinte"));
    assert!(t.contains("'=SOMME(A1)"), "formule neutralisée");
    assert!(!t.contains("@ent.local"), "aucun courriel");
    assert_eq!(e.lignes as usize, t.matches("\r\n").count() - 1);
    // Trace : événement sans contenu.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'personnel.export_realise'
            AND payload::text NOT LIKE '%Dupont%'",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(n, 1);
    // États inconnus refusés.
    let r = ent
        .exporter_agents_for_actor(etab, dir, "direction", &["x".to_string()])
        .await;
    assert!(matches!(
        r,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
            | Err(EntDbError::Domain(DomainError::ValeurInvalide))
    ));
    // Services et répartition.
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let sfx = Uuid::new_v4().simple().to_string()[..6].to_string();
    let classe = ent
        .referentiel_creer_classe(
            "administratif",
            etab,
            Some(annee.id),
            &format!("P9{sfx}"),
            Some("4e"),
            Some("4EME"),
        )
        .await
        .unwrap()
        .id;
    let matiere = ent
        .create_matiere(
            CreateMatiere {
                etablissement_id: etab,
                code: format!("M{sfx}"),
                libelle: "Maths".into(),
                source_nomenclature: None,
            },
            None,
        )
        .await
        .unwrap()
        .id;
    ent.creer_service_for_actor(
        etab,
        dir,
        "direction",
        &CreerServiceBody {
            annee_id: Some(annee.id),
            classe_id: Some(classe),
            matiere_id: Some(matiere),
            heures_hebdo: Some(3.0),
            titulaire: Some(TitulaireInitialBody {
                agent_id: a,
                du: Some(annee.date_debut),
                heures_hebdo: Some(3.0),
            }),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let s = ent
        .exporter_services_for_actor(etab, dir, "direction", annee.id)
        .await
        .unwrap();
    let ts = texte(&s);
    assert_eq!(s.lignes, 1);
    assert!(
        ts.contains("Maths") && ts.contains("Dupont") && ts.contains("3.00"),
        "{ts}"
    );
    let r = ent
        .exporter_repartition_for_actor(etab, dir, "direction", annee.id)
        .await
        .unwrap();
    let tr = texte(&r);
    assert_eq!(r.lignes, 1);
    assert!(
        tr.contains("titulaire") && tr.contains(&a.to_string()),
        "{tr}"
    );
    // Droits : un professeur n'exporte rien.
    assert!(matches!(
        ent.exporter_agents_for_actor(etab, prof, "prof", &[]).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.exporter_services_for_actor(etab, prof, "prof", annee.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.exporter_repartition_for_actor(etab, prof, "prof", annee.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Cloisonnement : l'année d'un autre établissement est introuvable.
    let autre = Uuid::new_v4();
    let dir2 = compte(&ent, autre, "direction", "Autre direction").await;
    let r = ent
        .exporter_services_for_actor(autre, dir2, "direction", annee.id)
        .await;
    assert!(
        matches!(r, Err(EntDbError::Domain(DomainError::NotFound))),
        "{r:?}"
    );
    let r = ent
        .exporter_repartition_for_actor(autre, dir2, "direction", annee.id)
        .await;
    assert!(matches!(r, Err(EntDbError::Domain(DomainError::NotFound))));
}
