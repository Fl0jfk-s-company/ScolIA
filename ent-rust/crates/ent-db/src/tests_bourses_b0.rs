//! Socle 26, lot B0 : campagnes et dossiers de bourse. Tests d'attaque et de parcours contre la base locale de test (feature `labo`).
//! Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::bourses_b0::{
    AccorderDossier, CreerCampagne, InstruireDossier, MotiverDossier, OuvrirDossier,
};
use crate::tests_evaluations::labo;
use chrono::Duration;
use uuid::Uuid;

fn annee_unique() -> String {
    // Une année par exécution : la base de test est partagée entre les passes.
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000;
    format!("{n}-{}", n + 1)
}

#[tokio::test]
async fn parcours_d_un_dossier_de_la_demande_a_l_accord_puis_l_annulation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta, prof) = (
        cast.etablissement_id,
        cast.compta.user_id,
        cast.prof.user_id,
    );
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cmd = CreerCampagne {
        annee_scolaire: annee_unique(),
        libelle: "Bourses test".into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(60),
    };
    // Le professeur et la famille ne gèrent pas les bourses.
    assert!(matches!(
        ent.bourses_campagne_creer_for_actor(etab, prof, "prof", cmd.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.bourses_campagnes_for_actor(etab, cast.parent_lea.user_id, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, compta, "compta", cmd.clone())
        .await
        .unwrap();
    assert!(!camp.close);
    assert!(matches!(
        ent.bourses_campagne_creer_for_actor(etab, compta, "compta", cmd)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let mauvaise = CreerCampagne {
        annee_scolaire: "2026-2028".into(),
        libelle: "x".into(),
        ouverture: jour,
        cloture_prevue: jour,
    };
    assert!(matches!(
        ent.bourses_campagne_creer_for_actor(etab, compta, "compta", mauvaise)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));

    let eleve = cast.eleve_lea_id;
    let d = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: eleve,
                reference_externe: Some("N-123".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!((d.statut.as_str(), d.version), ("demande", 1));
    // Un seul dossier actif par élève et par campagne.
    let doublon = OuvrirDossier {
        campagne_id: camp.id,
        eleve_id: eleve,
        reference_externe: None,
    };
    assert!(matches!(
        ent.bourses_dossier_ouvrir_for_actor(etab, compta, "compta", doublon)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));

    let d = ent
        .bourses_dossier_instruire_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            InstruireDossier { version: 1 },
        )
        .await
        .unwrap();
    assert_eq!((d.statut.as_str(), d.version), ("instruction", 2));
    // Version périmée refusée ; geste hors transition refusé ; accord invalide refusé.
    let perime = ent
        .bourses_dossier_instruire_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            InstruireDossier { version: 1 },
        )
        .await;
    assert!(matches!(
        perime,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let ac = |version, echelon, montant, mode: &str| AccorderDossier {
        version,
        echelon,
        montant_annuel_centimes: montant,
        mode_versement: mode.into(),
    };
    for mauvais in [
        ac(2, 0, 10_000, "famille"),
        ac(2, 3, 0, "famille"),
        ac(2, 3, 500_001, "famille"),
        ac(2, 3, 10_000, "cash"),
    ] {
        assert!(matches!(
            ent.bourses_dossier_accorder_for_actor(etab, compta, "compta", d.id, mauvais)
                .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    let d = ent
        .bourses_dossier_accorder_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            ac(2, 3, 45_000, "deduction"),
        )
        .await
        .unwrap();
    assert_eq!(
        (d.statut.as_str(), d.echelon, d.montant_annuel_centimes),
        ("accordee", Some(3), Some(45_000))
    );
    // Un dossier accordé ne se refuse pas ; il s'annule avec un motif.
    let refus_apres = ent
        .bourses_dossier_refuser_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            MotiverDossier {
                version: 3,
                motif: "non".into(),
                motif_code: None,
            },
        )
        .await;
    assert!(matches!(
        refus_apres,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let sans_motif = ent
        .bourses_dossier_annuler_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            MotiverDossier {
                version: 3,
                motif: "  ".into(),
                motif_code: None,
            },
        )
        .await;
    assert!(matches!(
        sans_motif,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let d = ent
        .bourses_dossier_annuler_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            MotiverDossier {
                version: 3,
                motif: "Erreur de saisie".into(),
                motif_code: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (d.statut.as_str(), d.montant_annuel_centimes),
        ("annulee", None)
    );

    // L'historique garde les quatre états ; il ne se modifie pas.
    let h = ent
        .bourses_dossier_historique_for_actor(etab, compta, "compta", d.id)
        .await
        .unwrap();
    assert_eq!(
        h.iter().map(|x| x.geste.as_str()).collect::<Vec<_>>(),
        ["demande", "instruction", "accord", "annulation"]
    );
    assert_eq!(h[2].montant_annuel_centimes, Some(45_000));
    assert!(
        sqlx::query("UPDATE brs_dossier_historique SET motif = 'x' WHERE dossier_id = $1")
            .bind(d.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM brs_dossier WHERE id = $1")
        .bind(d.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // Annulé : le dossier ne change plus, mais l'élève peut en rouvrir un nouveau.
    assert!(sqlx::query(
        "UPDATE brs_dossier SET motif = 'autre', version = version + 1 WHERE id = $1"
    )
    .bind(d.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
    let neuf = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: eleve,
                reference_externe: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(neuf.statut, "demande");
    let liste = ent
        .bourses_dossiers_for_actor(etab, compta, "compta", camp.id, None)
        .await
        .unwrap();
    assert_eq!(liste.len(), 2);
    let de_l_eleve = ent
        .bourses_dossiers_eleve_for_actor(etab, compta, "compta", eleve)
        .await
        .unwrap();
    assert!(de_l_eleve.iter().any(|x| x.id == neuf.id));
}

#[tokio::test]
async fn une_campagne_close_n_accepte_plus_de_dossier_et_le_refus_est_definitif() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cmd = CreerCampagne {
        annee_scolaire: annee_unique(),
        libelle: "Bourses close".into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(30),
    };
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, dir, "direction", cmd)
        .await
        .unwrap();
    let d = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            dir,
            "direction",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: cast.eleve_tom_id,
                reference_externe: None,
            },
        )
        .await
        .unwrap();
    let close = ent
        .bourses_campagne_clore_for_actor(etab, dir, "direction", camp.id)
        .await
        .unwrap();
    assert!(close.close);
    assert!(
        ent.bourses_campagne_clore_for_actor(etab, dir, "direction", camp.id)
            .await
            .unwrap()
            .close,
        "idempotent"
    );
    let autre = OuvrirDossier {
        campagne_id: camp.id,
        eleve_id: cast.eleve_lea_id,
        reference_externe: None,
    };
    assert!(matches!(
        ent.bourses_dossier_ouvrir_for_actor(etab, dir, "direction", autre)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Les dossiers en cours se décident quand même ; le refus porte un motif et ne se rouvre pas.
    let r = ent
        .bourses_dossier_refuser_for_actor(
            etab,
            dir,
            "direction",
            d.id,
            MotiverDossier {
                version: 1,
                motif: "Ressources au-dessus du plafond".into(),
                motif_code: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(r.statut, "refusee");
    let apres = ent
        .bourses_dossier_instruire_for_actor(
            etab,
            dir,
            "direction",
            d.id,
            InstruireDossier { version: 2 },
        )
        .await;
    assert!(matches!(
        apres,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Un autre établissement ne voit rien.
    let ailleurs = ent
        .bourses_dossiers_for_actor(Uuid::new_v4(), dir, "direction", camp.id, None)
        .await;
    assert!(ailleurs.is_err() || ailleurs.unwrap().is_empty());
}
