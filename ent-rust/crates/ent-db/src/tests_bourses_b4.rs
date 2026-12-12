//! Socle 26, lot B4 : échéances trimestrielles de versement à la famille. Base locale de test (feature `labo`).

use super::*;
use crate::bourses_b0::{AccorderDossier, CreerCampagne, MotiverDossier, OuvrirDossier};
use crate::bourses_b4::*;
use crate::tests_evaluations::labo;
use chrono::Duration;
use uuid::Uuid;

#[tokio::test]
async fn l_accord_en_mode_famille_cree_trois_echeances_que_la_comptabilite_verse() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2800;
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, compta, "compta", CreerCampagne { annee_scolaire: format!("{n}-{}", n + 1), libelle: "B4".into(), ouverture: jour, cloture_prevue: jour + Duration::days(30) })
        .await
        .unwrap();
    let d1 = ent.bourses_dossier_ouvrir_for_actor(etab, compta, "compta", OuvrirDossier { campagne_id: camp.id, eleve_id: cast.eleve_lea_id, reference_externe: None }).await.unwrap();
    let d2 = ent.bourses_dossier_ouvrir_for_actor(etab, compta, "compta", OuvrirDossier { campagne_id: camp.id, eleve_id: cast.eleve_tom_id, reference_externe: None }).await.unwrap();

    // Mode déduction : aucune échéance. Mode famille : trois, reliquat de centimes au premier trimestre.
    ent.bourses_dossier_accorder_for_actor(etab, compta, "compta", d2.id, AccorderDossier { version: 1, echelon: 2, montant_annuel_centimes: 90_000, mode_versement: "deduction".into() }).await.unwrap();
    let d1 = ent.bourses_dossier_accorder_for_actor(etab, compta, "compta", d1.id, AccorderDossier { version: 1, echelon: 4, montant_annuel_centimes: 100_000, mode_versement: "famille".into() }).await.unwrap();
    let toutes = ent.bourses_echeances_for_actor(etab, compta, "compta", Some("prevue"), None).await.unwrap();
    let siennes: Vec<_> = toutes.iter().filter(|e| e.dossier_id == d1.id).collect();
    assert_eq!(siennes.len(), 3);
    assert_eq!(siennes.iter().map(|e| e.montant_centimes).sum::<i64>(), 100_000);
    assert_eq!(siennes.iter().find(|e| e.trimestre == 1).unwrap().montant_centimes, 33_334);
    assert!(toutes.iter().all(|e| e.dossier_id != d2.id), "la déduction ne crée aucune échéance");

    // Filtres et refus : trimestre inconnu, parent.
    assert!(matches!(ent.bourses_echeances_for_actor(etab, compta, "compta", None, Some(4)).await, Err(EntDbError::Refus(RefusMetier::Invalide, _))));
    assert!(matches!(ent.bourses_echeances_for_actor(etab, cast.parent_lea.user_id, "parent", None, None).await, Err(EntDbError::Forbidden)));

    // Versement : référence obligatoire, pas de date future, une seule fois.
    let t1 = siennes.iter().find(|e| e.trimestre == 1).unwrap().id;
    let verse = |d, r: &str| VerserEcheance { versee_le: d, reference_versement: r.into() };
    assert!(matches!(ent.bourses_echeance_verser_for_actor(etab, compta, "compta", t1, verse(jour, " ")).await, Err(EntDbError::Refus(RefusMetier::Invalide, _))));
    assert!(matches!(ent.bourses_echeance_verser_for_actor(etab, compta, "compta", t1, verse(jour + Duration::days(1), "VIR-1")).await, Err(EntDbError::Refus(RefusMetier::Invalide, _))));
    assert!(matches!(ent.bourses_echeance_verser_for_actor(etab, cast.parent_lea.user_id, "parent", t1, verse(jour, "VIR-1")).await, Err(EntDbError::Forbidden)));
    let v = ent.bourses_echeance_verser_for_actor(etab, compta, "compta", t1, verse(jour, "VIR-1")).await.unwrap();
    assert_eq!((v.statut.as_str(), v.reference_versement.as_deref()), ("versee", Some("VIR-1")));
    assert!(matches!(ent.bourses_echeance_verser_for_actor(etab, compta, "compta", t1, verse(jour, "VIR-2")).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    assert!(matches!(ent.bourses_echeance_verser_for_actor(etab, compta, "compta", Uuid::new_v4(), verse(jour, "VIR-3")).await, Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))));

    // Famille : Léa voit ses trois échéances, pas le foyer de Tom.
    let miennes = ent.bourses_mes_echeances_for_actor(etab, cast.parent_lea.user_id, "parent").await.unwrap();
    assert!(miennes.iter().filter(|e| e.annee_scolaire == camp.annee_scolaire).count() == 3);
    assert!(ent.bourses_mes_echeances_for_actor(etab, cast.parent_tom.user_id, "parent").await.unwrap().iter().all(|e| e.annee_scolaire != camp.annee_scolaire));
    assert!(matches!(ent.bourses_mes_echeances_for_actor(etab, compta, "compta").await, Err(EntDbError::Forbidden)));

    // L'annulation du dossier annule les échéances encore prévues ; la versée reste.
    ent.bourses_dossier_annuler_for_actor(etab, compta, "compta", d1.id, MotiverDossier { version: d1.version, motif: "départ".into(), motif_code: Some("changement_de_situation".into()) }).await.unwrap();
    let apres = ent.bourses_echeances_for_actor(etab, compta, "compta", None, None).await.unwrap();
    let siennes: Vec<_> = apres.iter().filter(|e| e.dossier_id == d1.id).collect();
    assert_eq!(siennes.iter().filter(|e| e.statut == "annulee").count(), 2);
    assert_eq!(siennes.iter().filter(|e| e.statut == "versee").count(), 1);
    // La base refuse de modifier ou d'effacer une échéance.
    assert!(sqlx::query("UPDATE brs_echeance SET montant_centimes = 1 WHERE id = $1").bind(t1).execute(ent.pool_verif()).await.is_err());
    assert!(sqlx::query("DELETE FROM brs_echeance WHERE id = $1").bind(t1).execute(ent.pool_verif()).await.is_err());
}
