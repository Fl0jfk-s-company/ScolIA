//! Socle 46, lots DEM7 et DEM13 : annuaire des élus, accord exprès et export limité, purge tracée. Base locale (`labo`).

use super::*;
use crate::espace_elu::{AjouterRepresentant, CreerAssociation};
use crate::instances_dem0::CreerInstance;
use crate::tests_evaluations::labo;
use chrono::Duration;
use uuid::Uuid;

#[tokio::test]
async fn accord_expres_export_annuaire_et_purge() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, parent) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
    );
    let jour = domain_eleve::horloge::jour_paris();
    let debut = jour - Duration::days(30);
    let annee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, $4, $5)")
        .bind(annee)
        .bind(etab)
        .bind(format!("ELU-{annee}"))
        .bind(debut)
        .bind(jour + Duration::days(200))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let classe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau) VALUES ($1, $2, $3, $4, '4B', '4EME')")
        .bind(classe)
        .bind(etab)
        .bind(annee)
        .bind(format!("4B{}", &classe.simple().to_string()[..6]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1, $2, 'EluEnfant', 'Enfant', 'actif', now(), now())")
        .bind(eleve)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) VALUES (gen_random_uuid(), $1, $2, $3, $4, $5)")
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .bind(classe)
        .bind(debut)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, user_id) VALUES (gen_random_uuid(), $1, 'Delta', 'Parent', $2) ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(parent)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let personne: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(parent)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, autorite_parentale) VALUES (gen_random_uuid(), $1, $2, $3, 'parent', true)")
        .bind(etab)
        .bind(eleve)
        .bind(personne)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    // Accord exprès : aucun export sans accord, puis accord, puis retrait ; chaque export est journalisé.
    let creer = || CreerAssociation {
        nom: format!("APE {annee}"),
        presentation: None,
        contact_public: None,
    };
    assert!(matches!(
        ent.association_creer_for_actor(etab, cast.prof.user_id, "prof", creer())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let asso = ent
        .association_creer_for_actor(etab, dir, "direction", creer())
        .await
        .unwrap();
    ent.representant_ajouter_for_actor(
        etab,
        dir,
        "direction",
        asso,
        AjouterRepresentant {
            personne_id: personne,
            qualite: "Présidente".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.association_exporter_for_actor(etab, dir, "direction", asso)
            .await
            .unwrap()
            .nombre,
        0
    );
    assert!(
        matches!(
            ent.accord_association_poser(etab, dir, asso, true).await,
            Err(EntDbError::Forbidden)
        ),
        "seul un parent consent"
    );
    ent.accord_association_poser(etab, parent, asso, true)
        .await
        .unwrap();
    let export = ent
        .association_exporter_for_actor(etab, dir, "direction", asso)
        .await
        .unwrap();
    assert_eq!(export.nombre, 1);
    assert!(!export.csv.contains("EluEnfant"), "aucun nom d'enfant");
    assert!(matches!(
        ent.association_exporter_for_actor(etab, parent, "parent", asso)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.accord_association_poser(etab, parent, asso, false)
        .await
        .unwrap();
    assert_eq!(
        ent.association_exporter_for_actor(etab, dir, "direction", asso)
            .await
            .unwrap()
            .nombre,
        0,
        "accord révoqué"
    );
    let journal: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_asso_export WHERE etablissement_id = $1 AND association_id = $2",
    )
    .bind(etab)
    .bind(asso)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(journal, 3);
    assert!(sqlx::query(
        "UPDATE ent_asso_consentement SET accorde = true WHERE association_id = $1"
    )
    .bind(asso)
    .execute(ent.pool_verif())
    .await
    .is_err());

    // Annuaire : un élu, sans coordonnée ; un inconnu n'y accède pas.
    let ca = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerInstance {
                type_code: Some("ca".into()),
                libelle: None,
                annee_id: annee,
                du: debut,
                au: None,
            },
        )
        .await
        .unwrap()
        .id;
    let siege = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_instance_siege (id, etablissement_id, instance_id, college_code, rang, qualite, voix) VALUES ($1, $2, $3, 'parents', 1, 'titulaire', 'deliberative')")
        .bind(siege)
        .bind(etab)
        .bind(ca)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_mandat (id, etablissement_id, instance_id, siege_id, personne_id, fondement, piece_id, du, saisi_par) VALUES (gen_random_uuid(), $1, $2, $3, $4, 'election', gen_random_uuid(), $5, $6)")
        .bind(etab)
        .bind(ca)
        .bind(siege)
        .bind(personne)
        .bind(debut)
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let a = ent
        .annuaire_elus_for_actor(etab, parent, "parent")
        .await
        .unwrap();
    assert!(
        a.elus
            .iter()
            .any(|e| e.qualite == "titulaire" && e.classe.is_none()),
        "{a:?}"
    );
    assert!(matches!(
        ent.annuaire_elus_for_actor(etab, Uuid::new_v4(), "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Purge : rien sans durée réglée ; aperçu, confirmation, trace ; les autres émargements restent intangibles.
    let ancienne = Uuid::new_v4();
    let recente = Uuid::new_v4();
    let mut emargements = Vec::new();
    for (id, scrutin) in [
        (ancienne, jour - Duration::days(1200)),
        (recente, jour - Duration::days(60)),
    ] {
        sqlx::query(
            "INSERT INTO ent_election (id, etablissement_id, instance_id, categorie, libelle, mode_code, sieges_titulaires, date_reference, date_scrutin,
                liste_le, candidatures_le, etat, proclamee_le, recours_jusqu_au, cree_par)
             VALUES ($1, $2, $3, 'parents', 'Élection', 'proportionnelle_plus_fort_reste', 1, $4, $4, $4, $4, 'proclamee', $4, $4, $5)",
        )
        .bind(id)
        .bind(etab)
        .bind(ca)
        .bind(scrutin)
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        let electeur = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_election_electeur (id, etablissement_id, election_id, personne_id, raison_code, inscrit_par) VALUES ($1, $2, $3, $4, 'autorite_parentale', 'calcul')")
            .bind(electeur)
            .bind(etab)
            .bind(id)
            .bind(personne)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        let emargement = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_election_emargement (id, etablissement_id, election_id, electeur_id, modalite, saisi_par) VALUES ($1, $2, $3, $4, 'urne', $5)")
            .bind(emargement)
            .bind(etab)
            .bind(id)
            .bind(electeur)
            .bind(dir)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        emargements.push(emargement);
    }
    sqlx::query("DELETE FROM ent_election_conservation WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.election_purger_for_actor(etab, dir, "direction", ancienne, true, None)
            .await
            .is_err(),
        "durée non réglée"
    );
    ent.conservation_duree_regler_for_actor(etab, dir, "direction", "parents", 24)
        .await
        .unwrap();
    let c = ent
        .conservation_elections_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(c.apercu.iter().any(|e| e.election_id == ancienne));
    assert!(c.apercu.iter().all(|e| e.election_id != recente));
    assert!(
        ent.election_purger_for_actor(etab, dir, "direction", ancienne, false, None)
            .await
            .is_err(),
        "confirmation"
    );
    let p = ent
        .election_purger_for_actor(
            etab,
            dir,
            "direction",
            ancienne,
            true,
            Some("visa 12".into()),
        )
        .await
        .unwrap();
    assert_eq!((p.electeurs, p.emargements), (1, 1));
    assert!(
        ent.election_purger_for_actor(etab, dir, "direction", ancienne, true, None)
            .await
            .is_err(),
        "déjà purgée"
    );
    assert!(
        ent.election_purger_for_actor(etab, dir, "direction", recente, true, None)
            .await
            .is_err(),
        "non échue"
    );
    assert!(
        sqlx::query("DELETE FROM ent_election_emargement WHERE id = $1")
            .bind(emargements[1])
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "ajout seul"
    );
}
