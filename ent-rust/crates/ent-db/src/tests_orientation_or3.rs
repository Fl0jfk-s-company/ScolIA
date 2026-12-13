//! Socle 37, lot OR3 : entretiens d'orientation, rencontres obligatoires, faits partagés par la psychologue.
//! Tests contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::orientation_or3::*;
use crate::tests_evaluations::labo;
use uuid::Uuid;

#[test]
fn etats_rencontre_regles_pures() {
    assert!(rencontre_exige_motif("refusee"));
    assert!(rencontre_exige_motif("impossible"));
    assert!(!rencontre_exige_motif("faite"));
    assert!(rencontre_a_relancer("attendue"));
    assert!(rencontre_a_relancer("proposee"));
    assert!(!rencontre_a_relancer("faite"));
    let c = compter_etats(&["attendue", "faite", "faite", "refusee"]);
    assert_eq!(c.iter().map(|x| x.1).sum::<i64>(), 4);
}

#[tokio::test]
async fn entretien_cycle_et_compte_rendu_masque() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let eleve = cast.eleves[4].id;
    let dir = (cast.direction.user_id, "direction");
    let e = ent
        .orientation_entretien_demander_for_actor(
            etab,
            dir.0,
            dir.1,
            DemanderEntretien {
                eleve_id: eleve,
                nature: "orientation".into(),
                motif: Some("Projet après la 3e".into()),
                avec_psy: false,
                prevu_le: None,
                participants: vec![],
            },
        )
        .await
        .unwrap();
    assert_eq!(e.etat, "demande");
    // Nature inconnue refusée.
    assert!(ent
        .orientation_entretien_demander_for_actor(
            etab,
            dir.0,
            dir.1,
            DemanderEntretien {
                eleve_id: eleve,
                nature: "bidon".into(),
                motif: None,
                avec_psy: false,
                prevu_le: None,
                participants: vec![],
            },
        )
        .await
        .is_err());
    let e = ent
        .orientation_entretien_fixer_for_actor(
            etab,
            dir.0,
            dir.1,
            e.id,
            FixerEntretien {
                prevu_le: chrono::Utc::now() + chrono::Duration::days(3),
                participants: vec![],
                version: e.version,
            },
        )
        .await
        .unwrap();
    assert_eq!(e.etat, "fixe");
    // Version périmée : conflit.
    assert!(ent
        .orientation_entretien_tenir_for_actor(
            etab,
            dir.0,
            dir.1,
            e.id,
            TenirEntretien {
                points_abordes: Some("x".into()),
                suites: None,
                tenu_le: None,
                version: e.version - 1,
            },
        )
        .await
        .is_err());
    let e = ent
        .orientation_entretien_tenir_for_actor(
            etab,
            dir.0,
            dir.1,
            e.id,
            TenirEntretien {
                points_abordes: Some("Voie générale envisagée".into()),
                suites: Some("Rencontrer la conseillère".into()),
                tenu_le: None,
                version: e.version,
            },
        )
        .await
        .unwrap();
    assert_eq!(e.etat, "tenu");
    assert!(!e.compte_rendu_masque);
    assert_eq!(e.points_abordes.as_deref(), Some("Voie générale envisagée"));
    // Parent, comptabilité, professeur sans droit d'entretien : rien.
    for (qui, role) in [
        (cast.parent_lea.user_id, "parent"),
        (cast.compta.user_id, "compta"),
    ] {
        assert!(
            matches!(
                ent.orientation_entretiens_eleve_for_actor(etab, qui, role, eleve)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{role}"
        );
    }
    assert!(matches!(
        ent.orientation_entretien_tenir_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            e.id,
            TenirEntretien {
                points_abordes: None,
                suites: None,
                tenu_le: None,
                version: e.version
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Annuler un entretien tenu : conflit.
    assert!(ent
        .orientation_entretien_annuler_for_actor(
            etab,
            dir.0,
            dir.1,
            e.id,
            AnnulerEntretien {
                motif: "erreur".into(),
                version: e.version
            }
        )
        .await
        .is_err());
}

#[tokio::test]
async fn rencontres_ouvrir_marquer_tableau() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let p = ent.pool_verif();
    let niveau = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, $3)")
        .bind(niveau)
        .bind(etab)
        .bind(format!("N{}", &niveau.to_string()[..8]))
        .execute(p)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_classe SET niveau_id = $2 WHERE etablissement_id = $1 AND code = '3C' AND annee_id IN (SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante)")
        .bind(etab)
        .bind(niveau)
        .execute(p)
        .await
        .unwrap();
    let dir = (cast.direction.user_id, "direction");
    // Le secrétariat n'ouvre pas la campagne.
    assert!(matches!(
        ent.orientation_rencontres_ouvrir_for_actor(
            etab,
            cast.compta.user_id,
            "compta",
            OuvrirRencontres {
                niveau_ids: vec![niveau]
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let n = ent
        .orientation_rencontres_ouvrir_for_actor(
            etab,
            dir.0,
            dir.1,
            OuvrirRencontres {
                niveau_ids: vec![niveau],
            },
        )
        .await
        .unwrap();
    assert_eq!(n, 2, "Neville et Cedric");
    // Idempotent.
    assert_eq!(
        ent.orientation_rencontres_ouvrir_for_actor(
            etab,
            dir.0,
            dir.1,
            OuvrirRencontres {
                niveau_ids: vec![niveau]
            }
        )
        .await
        .unwrap(),
        0
    );
    let t = ent
        .orientation_rencontres_for_actor(etab, dir.0, dir.1, FiltreRencontres::default())
        .await
        .unwrap();
    assert_eq!(t.synthese.attendues, 2);
    assert_eq!(t.lignes.len(), 2);
    // Refus sans motif : invalide ; avec motif : accepté.
    let eleve = cast.eleves[4].id;
    assert!(ent
        .orientation_rencontre_marquer_for_actor(
            etab,
            dir.0,
            dir.1,
            eleve,
            MarquerRencontre {
                etat: "refusee".into(),
                motif: None,
                entretien_id: None
            }
        )
        .await
        .is_err());
    let r = ent
        .orientation_rencontre_marquer_for_actor(
            etab,
            dir.0,
            dir.1,
            eleve,
            MarquerRencontre {
                etat: "refusee".into(),
                motif: Some("La famille décline".into()),
                entretien_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(r.etat, "refusee");
    // Entretien « rencontre obligatoire » tenu pour l'autre élève : la rencontre devient « faite ».
    let autre = cast.eleves[8].id;
    let e = ent
        .orientation_entretien_demander_for_actor(
            etab,
            dir.0,
            dir.1,
            DemanderEntretien {
                eleve_id: autre,
                nature: "rencontre_obligatoire".into(),
                motif: None,
                avec_psy: false,
                prevu_le: None,
                participants: vec![],
            },
        )
        .await
        .unwrap();
    ent.orientation_entretien_tenir_for_actor(
        etab,
        dir.0,
        dir.1,
        e.id,
        TenirEntretien {
            points_abordes: None,
            suites: None,
            tenu_le: None,
            version: e.version,
        },
    )
    .await
    .unwrap();
    let t = ent
        .orientation_rencontres_for_actor(etab, dir.0, dir.1, FiltreRencontres::default())
        .await
        .unwrap();
    assert_eq!(t.synthese.faites, 1);
    assert_eq!(t.synthese.refusees, 1);
    // Parent : pas de tableau.
    assert!(ent
        .orientation_rencontres_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            FiltreRencontres::default()
        )
        .await
        .is_err());
}

#[tokio::test]
async fn faits_psy_partage_retrait_et_fil() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let eleve = cast.eleves[4].id;
    let psy = (cast.psys[0].user_id, "psy");
    let dir = (cast.direction.user_id, "direction");
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    // Seule la psychologue partage.
    assert!(matches!(
        ent.orientation_fait_psy_partager_for_actor(
            etab,
            dir.0,
            dir.1,
            eleve,
            PartagerFaitPsy {
                le: jour,
                libelle: "Entretien réalisé".into()
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let f = ent
        .orientation_fait_psy_partager_for_actor(
            etab,
            psy.0,
            psy.1,
            eleve,
            PartagerFaitPsy {
                le: jour,
                libelle: "Entretien réalisé".into(),
            },
        )
        .await
        .unwrap();
    let l = ent
        .orientation_faits_psy_for_actor(etab, dir.0, dir.1, eleve)
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    let fil = ent
        .orientation_fil_eleve_for_actor(etab, dir.0, dir.1, eleve)
        .await
        .unwrap();
    assert!(fil.iter().any(|x| x.genre == "psy"));
    ent.orientation_fait_psy_retirer_for_actor(etab, psy.0, psy.1, f.id)
        .await
        .unwrap();
    assert!(ent
        .orientation_faits_psy_for_actor(etab, dir.0, dir.1, eleve)
        .await
        .unwrap()
        .is_empty());
}
