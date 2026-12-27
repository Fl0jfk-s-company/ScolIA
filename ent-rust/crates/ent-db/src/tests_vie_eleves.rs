//! Socle 46, lot DEM8 : dépôt d'un projet par un élève élu, avis, transmission au CA, réponse datée, formation des
//! délégués et absence pour mandat proposée. Base locale (feature `labo`).

use super::*;
use crate::instances_dem0::{AjouterSiege, CreerInstance, SaisirMandat};
use crate::seances_instances::CreerSeance;
use crate::tests_evaluations::labo;
use crate::vie_eleves::{
    AvisProjet, CreerFormation, DeposerProjet, PresenceFormation, ReponseProjet,
};
use chrono::{Duration, NaiveDate, NaiveTime};
use uuid::Uuid;

#[tokio::test]
async fn projet_formation_et_absence_pour_mandat() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, cpe, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.prof.user_id,
    );
    // Le compte sert d'élève : il est relié à une fiche élève neuve.
    let compte = cast.parent_tom.user_id;
    let jour = domain_eleve::horloge::jour_paris();
    let debut = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap().min(jour);
    let annee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, $4, $5)")
        .bind(annee)
        .bind(etab)
        .bind(format!("DEM8-{annee}"))
        .bind(debut)
        .bind(jour + Duration::days(300))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1, $2, 'Dem8Elu', 'Enfant', 'actif', now(), now())")
        .bind(eleve)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(compte)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(compte)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES ($1, $2, 'Dem8Elu', 'Enfant', $3)")
        .bind(personne)
        .bind(etab)
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();

    let creer = |code: &str| CreerInstance {
        type_code: Some(code.into()),
        libelle: None,
        annee_id: annee,
        du: debut,
        au: None,
    };
    let cvl = ent
        .instance_creer_for_actor(etab, dir, "direction", creer("cvl"))
        .await
        .unwrap()
        .id;
    let depot = || DeposerProjet {
        instance_id: cvl,
        titre: "Foyer".into(),
        description: "Rouvrir le foyer".into(),
        porteurs_texte: None,
    };
    assert!(
        matches!(
            ent.projet_eleves_deposer_for_actor(etab, compte, depot())
                .await,
            Err(EntDbError::Forbidden)
        ),
        "pas encore élu"
    );
    let siege = ent
        .instance_siege_ajouter_for_actor(
            etab,
            dir,
            "direction",
            cvl,
            AjouterSiege {
                college_code: Some("eleves".into()),
                qualite: None,
                titulaire_siege_id: None,
                voix: None,
                libelle: None,
            },
        )
        .await
        .unwrap()
        .id;
    let mandat = ent
        .mandat_saisir_for_actor(
            etab,
            dir,
            "direction",
            SaisirMandat {
                siege_id: siege,
                personne_id: personne,
                fondement: "designation".into(),
                du: debut,
                au_prevu: None,
                designant: None,
                piece_id: None,
            },
        )
        .await
        .unwrap()
        .id;
    assert!(matches!(
        ent.projet_eleves_deposer_for_actor(etab, prof, depot())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let p = ent
        .projet_eleves_deposer_for_actor(etab, compte, depot())
        .await
        .unwrap();
    assert_eq!(p.echeance, jour + Duration::days(30));
    assert!(!p.en_retard);
    assert!(ent
        .mes_projets_eleves_for_actor(etab, compte)
        .await
        .unwrap()
        .projets
        .iter()
        .any(|x| x.id == p.id));

    // Un projet ancien sans réponse est signalé en retard.
    sqlx::query("UPDATE ent_projet_eleves SET depose_le = $2 WHERE id = $1")
        .bind(p.id)
        .bind(jour - Duration::days(31))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let suivi = ent
        .projets_eleves_for_actor(etab, cpe, "cpe")
        .await
        .unwrap();
    assert!(suivi.projets.iter().any(|x| x.id == p.id && x.en_retard));

    let ca = ent
        .instance_creer_for_actor(etab, dir, "direction", creer("ca"))
        .await
        .unwrap()
        .id;
    let seance = ent
        .seance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerSeance {
                instance_id: ca,
                date_seance: jour + Duration::days(20),
                heure: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
                lieu: None,
                urgence: false,
                motif_urgence: None,
                sans_quorum_de: None,
            },
        )
        .await
        .unwrap()
        .id;
    assert!(
        ent.projet_eleves_transmettre_for_actor(etab, dir, "direction", p.id, seance)
            .await
            .is_err(),
        "avant l'avis"
    );
    ent.projet_eleves_avis_for_actor(
        etab,
        cpe,
        "cpe",
        p.id,
        AvisProjet {
            favorable: true,
            avis: None,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.projet_eleves_transmettre_for_actor(etab, cpe, "cpe", p.id, seance)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(
        ent.projet_eleves_transmettre_for_actor(etab, dir, "direction", p.id, seance)
            .await
            .unwrap()
            .etat,
        "transmis_ca"
    );
    let repondre = || ReponseProjet {
        accepte: true,
        motif: "Accord, ouverture en janvier".into(),
    };
    assert!(matches!(
        ent.projet_eleves_repondre_for_actor(etab, prof, "prof", p.id, repondre())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let r = ent
        .projet_eleves_repondre_for_actor(etab, dir, "direction", p.id, repondre())
        .await
        .unwrap();
    assert_eq!(r.repondu_le, Some(jour));
    assert!(r.en_retard, "réponse donnée après l'échéance");
    assert!(
        ent.projet_eleves_repondre_for_actor(etab, dir, "direction", p.id, repondre())
            .await
            .is_err(),
        "une seule réponse"
    );

    let formation = ent
        .formation_delegues_creer_for_actor(
            etab,
            cpe,
            "cpe",
            CreerFormation {
                intitule: "Rôle du délégué".into(),
                date_formation: jour,
                heure: NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
                lieu: None,
            },
        )
        .await
        .unwrap();
    let forme = |l: Vec<crate::vie_eleves::DelegueFormation>| {
        l.iter().any(|d| d.mandat_id == mandat && d.forme)
    };
    assert!(!forme(
        ent.delegues_formation_for_actor(etab, cpe, "cpe")
            .await
            .unwrap()
    ));
    ent.formation_delegues_presences_for_actor(
        etab,
        cpe,
        "cpe",
        formation,
        vec![PresenceFormation {
            mandat_id: mandat,
            present: true,
        }],
    )
    .await
    .unwrap();
    assert!(forme(
        ent.delegues_formation_for_actor(etab, cpe, "cpe")
            .await
            .unwrap()
    ));

    // R-IVD25 : l'absence du jour est proposée justifiée, et reste à traiter.
    let absence = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif, statut) VALUES ($1, $2, $3, $4, $4, (SELECT code FROM ent_absence_motif LIMIT 1), 'a_traiter')")
        .bind(absence)
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let lignes = ent
        .absences_mandat_for_actor(etab, cpe, "cpe", jour, jour)
        .await
        .unwrap();
    assert!(
        lignes
            .iter()
            .any(|l| l.absence_id == Some(absence) && l.justification_proposee),
        "{lignes:?}"
    );
    assert!(matches!(
        ent.absences_mandat_for_actor(etab, prof, "prof", jour, jour)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let (statut,): (String,) = sqlx::query_as("SELECT statut FROM ent_absence WHERE id = $1")
        .bind(absence)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(statut, "a_traiter");
}
