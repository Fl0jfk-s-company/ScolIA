//! Socle 26, lot B2b : barème, cycle de l'accord, relances. Tests d'attaque contre la base locale de test (feature `labo`).
//! Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::bourses_b0::{AccorderDossier, CreerCampagne, OuvrirDossier};
use crate::bourses_b2::JoindrePiece;
use crate::bourses_b2b::{AccorderAvecCycle, DemanderRelances, LigneBareme, PoserBareme};
use crate::service::PgEnt;
use crate::tests_evaluations::labo;
use chrono::Duration;
use uuid::Uuid;

async fn campagne(
    ent: &PgEnt,
    etab: Uuid,
    compta: Uuid,
    libelle: &str,
) -> crate::bourses_b0::CampagneVue {
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000;
    let cmd = CreerCampagne {
        annee_scolaire: format!("{n}-{}", n + 1),
        libelle: libelle.into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(30),
    };
    ent.bourses_campagne_creer_for_actor(etab, compta, "compta", cmd)
        .await
        .unwrap()
}

fn ligne(cycle: &str, echelon: i16, montant: i64) -> LigneBareme {
    LigneBareme {
        cycle: cycle.into(),
        echelon,
        montant_annuel_centimes: montant,
        plafond_ressources_centimes: Some(2_000_000),
    }
}

#[tokio::test]
async fn le_bareme_borne_l_accord_par_cycle_et_se_fige_a_la_cloture() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let camp = campagne(&ent, etab, compta, "Barème").await;

    // Droit : ni la famille ni le professeur ne lisent ni ne posent le barème.
    assert!(matches!(
        ent.bourses_bareme_for_actor(etab, cast.parent_lea.user_id, "parent", camp.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.bourses_bareme_poser_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            camp.id,
            PoserBareme {
                lignes: vec![ligne("lycee", 1, 10_000)]
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Lignes invalides : échelon 4 au collège, doublon, liste vide.
    for mauvaises in [
        vec![ligne("college", 4, 10_000)],
        vec![ligne("lycee", 1, 10_000), ligne("lycee", 1, 20_000)],
        vec![],
    ] {
        assert!(matches!(
            ent.bourses_bareme_poser_for_actor(
                etab,
                compta,
                "compta",
                camp.id,
                PoserBareme { lignes: mauvaises }
            )
            .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    let b = ent
        .bourses_bareme_poser_for_actor(
            etab,
            compta,
            "compta",
            camp.id,
            PoserBareme {
                lignes: vec![ligne("college", 2, 20_000), ligne("lycee", 2, 30_000)],
            },
        )
        .await
        .unwrap();
    assert_eq!(b.lignes.len(), 2);
    // Une seconde pose met à jour la ligne, sans doublon.
    let b = ent
        .bourses_bareme_poser_for_actor(
            etab,
            compta,
            "compta",
            camp.id,
            PoserBareme {
                lignes: vec![ligne("college", 2, 21_000)],
            },
        )
        .await
        .unwrap();
    assert_eq!(b.lignes.len(), 2);
    assert_eq!(
        b.lignes
            .iter()
            .find(|l| l.cycle == "college")
            .map(|l| l.montant_annuel_centimes),
        Some(21_000)
    );

    let d = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: cast.eleve_lea_id,
                reference_externe: None,
            },
        )
        .await
        .unwrap();
    let accord = |echelon, montant| AccorderDossier {
        version: 1,
        echelon,
        montant_annuel_centimes: montant,
        mode_versement: "famille".into(),
    };
    let avec = |echelon, montant, cycle: &str| AccorderAvecCycle {
        accord: accord(echelon, montant),
        cycle: Some(cycle.into()),
    };
    // Collège échelon 4 : hors cycle. Montant différent du barème : refusé. Cycle inconnu : refusé.
    for mauvais in [
        avec(4, 21_000, "college"),
        avec(2, 99_999, "college"),
        avec(2, 21_000, "primaire"),
    ] {
        assert!(matches!(
            ent.bourses_dossier_accorder_cycle_for_actor(etab, compta, "compta", d.id, mauvais)
                .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    let ok = ent
        .bourses_dossier_accorder_cycle_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            avec(2, 21_000, "college"),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            ok.statut.as_str(),
            ok.cycle.as_deref(),
            ok.montant_annuel_centimes
        ),
        ("accordee", Some("college"), Some(21_000))
    );

    let d2 = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: cast.eleve_tom_id,
                reference_externe: None,
            },
        )
        .await
        .unwrap();
    // Le barème étant posé, l'accord sans cycle le contournerait : refusé.
    assert!(matches!(
        ent.bourses_dossier_accorder_cycle_for_actor(
            etab,
            compta,
            "compta",
            d2.id,
            AccorderAvecCycle {
                accord: accord(5, 12_345),
                cycle: None
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));

    // La base garde le barème : pas de suppression, et plus aucune pose une fois la campagne close.
    assert!(sqlx::query("DELETE FROM brs_bareme WHERE campagne_id = $1")
        .bind(camp.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    ent.bourses_campagne_clore_for_actor(etab, compta, "compta", camp.id)
        .await
        .unwrap();
    assert!(matches!(
        ent.bourses_bareme_poser_for_actor(
            etab,
            compta,
            "compta",
            camp.id,
            PoserBareme {
                lignes: vec![ligne("lycee", 3, 40_000)]
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Plus de relance sur une campagne close.
    assert!(matches!(
        ent.bourses_relancer_for_actor(
            etab,
            compta,
            "compta",
            camp.id,
            DemanderRelances::default()
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Le barème ne change aucun accord passé.
    let lu = ent
        .bourses_dossiers_eleve_for_actor(etab, compta, "compta", cast.eleve_lea_id)
        .await
        .unwrap();
    assert_eq!(
        lu.iter()
            .find(|x| x.id == d.id)
            .and_then(|x| x.montant_annuel_centimes),
        Some(21_000)
    );
}

async fn document_de(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve_document (id, etablissement_id, eleve_id, tiroir, titre) VALUES ($1, $2, $3, 'administratif', 'Pièce de test')")
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn la_relance_ne_part_qu_une_fois_par_semaine_sans_dire_la_piece_ni_atteindre_un_autre_foyer()
{
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let camp = campagne(&ent, etab, compta, "Relances").await;
    let d_lea = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: cast.eleve_lea_id,
                reference_externe: None,
            },
        )
        .await
        .unwrap();
    let d_tom = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: cast.eleve_tom_id,
                reference_externe: None,
            },
        )
        .await
        .unwrap();

    assert!(matches!(
        ent.bourses_incomplets_for_actor(etab, cast.parent_lea.user_id, "parent", camp.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.bourses_relancer_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            camp.id,
            DemanderRelances::default()
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let liste = ent
        .bourses_incomplets_for_actor(etab, compta, "compta", camp.id)
        .await
        .unwrap();
    assert_eq!(liste.len(), 2);
    assert!(liste
        .iter()
        .all(|x| x.pieces_manquantes == ["avis_imposition"] && !x.relance_recente));

    // L'avis d'imposition de Léa est joint : son dossier n'est plus incomplet.
    let doc = document_de(&ent, etab, cast.eleve_lea_id).await;
    ent.bourses_piece_joindre_for_actor(
        etab,
        compta,
        "compta",
        d_lea.id,
        JoindrePiece {
            document_id: doc,
            nature: "avis_imposition".into(),
        },
    )
    .await
    .unwrap();
    let liste = ent
        .bourses_incomplets_for_actor(etab, compta, "compta", camp.id)
        .await
        .unwrap();
    assert_eq!(
        liste.iter().map(|x| x.dossier_id).collect::<Vec<_>>(),
        [d_tom.id]
    );

    let corps_de = |parent: Uuid| {
        let ent = &ent;
        async move {
            sqlx::query_as::<_, (String,)>("SELECT corps FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'bourse_relance'")
                .bind(parent)
                .fetch_all(ent.pool_verif())
                .await
                .unwrap()
        }
    };
    let (tom_avant, lea_avant) = (
        corps_de(cast.parent_tom.user_id).await.len(),
        corps_de(cast.parent_lea.user_id).await.len(),
    );
    let bilan = ent
        .bourses_relancer_for_actor(etab, compta, "compta", camp.id, DemanderRelances::default())
        .await
        .unwrap();
    assert_eq!((bilan.relances, bilan.deja_relances_cette_semaine), (1, 0));
    // Rejeu : aucune seconde relance dans la semaine.
    let bilan = ent
        .bourses_relancer_for_actor(etab, compta, "compta", camp.id, DemanderRelances::default())
        .await
        .unwrap();
    assert_eq!((bilan.relances, bilan.deja_relances_cette_semaine), (0, 1));
    let liste = ent
        .bourses_incomplets_for_actor(etab, compta, "compta", camp.id)
        .await
        .unwrap();
    assert_eq!((liste[0].relances, liste[0].relance_recente), (1, true));

    // Seuls les responsables de Tom sont prévenus, une seule fois ; le texte ne dit ni la pièce ni un montant.
    let tom = corps_de(cast.parent_tom.user_id).await;
    assert_eq!(tom.len(), tom_avant + 1);
    assert!(tom
        .iter()
        .all(|c| !c.0.to_lowercase().contains("imposition")));
    assert_eq!(
        corps_de(cast.parent_lea.user_id).await.len(),
        lea_avant,
        "jamais le foyer d'un autre élève"
    );

    // Le journal des relances est en ajout seul.
    assert!(sqlx::query("DELETE FROM brs_relance WHERE dossier_id = $1")
        .bind(d_tom.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE brs_relance SET destinataires = 1 WHERE dossier_id = $1")
            .bind(d_tom.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}
