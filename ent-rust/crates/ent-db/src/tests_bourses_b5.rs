//! Socle 26, lot B5 : fonds social et fonds des cantines. Tests d'attaque contre la base locale de test (feature `labo`).

use super::*;
use crate::bourses_b5::{AccorderDemande, AjusterPlafond, CreerFonds, DeposerDemande, GesteVersion, MotiverDemande};
use crate::service::PgEnt;
use crate::tests_evaluations::labo;
use uuid::Uuid;

fn fonds(annee: &str, nature: &str, plafond: i64) -> CreerFonds {
    CreerFonds { annee_scolaire: annee.into(), nature: nature.into(), libelle: format!("Fonds {nature}"), plafond_annuel_centimes: plafond }
}

fn annee_libre() -> String {
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000; // année valide : 1990..=2200 (annee_scolaire_valide)
    format!("{n}-{}", n + 1)
}

async fn deposer(ent: &PgEnt, etab: Uuid, acteur: Uuid, fonds_id: Uuid, eleve: Uuid, cible: &str, montant: i64) -> Result<crate::bourses_b5::DemandeVue, EntDbError> {
    ent.bourses_fonds_demande_deposer_for_actor(etab, acteur, "compta", DeposerDemande { fonds_id, eleve_id: eleve, cible: cible.into(), montant_demande_centimes: montant }).await
}

#[tokio::test]
async fn le_fonds_tient_son_plafond_la_commission_ne_voit_pas_l_eleve_et_chaque_geste_est_garde() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let annee = annee_libre();

    // Droit : ni la famille ni le professeur ne gèrent un fonds.
    assert!(matches!(ent.bourses_fonds_creer_for_actor(etab, cast.parent_lea.user_id, "parent", fonds(&annee, "social", 100_000)).await, Err(EntDbError::Forbidden)));
    // Entrées invalides.
    for (a, n, p) in [("2026/2027", "social", 1000), (annee.as_str(), "mystere", 1000), (annee.as_str(), "social", 0)] {
        assert!(matches!(ent.bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(a, n, p)).await, Err(EntDbError::Refus(RefusMetier::Invalide, _))));
    }
    let social = ent.bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "social", 100_000)).await.unwrap();
    assert_eq!((social.reste_centimes, social.nature_libelle.as_str()), (100_000, "Fonds social"));
    assert!(matches!(ent.bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "social", 5)).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    let cantine = ent.bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "cantine", 50_000)).await.unwrap();

    // Le fonds des cantines ne finance que la restauration.
    assert!(matches!(deposer(&ent, etab, compta, cantine.id, cast.eleve_lea_id, "voyage", 1000).await, Err(EntDbError::Refus(RefusMetier::Invalide, _))));
    deposer(&ent, etab, compta, cantine.id, cast.eleve_lea_id, "restauration", 1000).await.unwrap();

    // Dépôt : cible et montant bornés ; une seule demande en attente par élève et par fonds.
    assert!(matches!(deposer(&ent, etab, compta, social.id, cast.eleve_lea_id, "yacht", 1000).await, Err(EntDbError::Refus(RefusMetier::Invalide, _))));
    assert!(matches!(deposer(&ent, etab, compta, social.id, cast.eleve_lea_id, "internat", 0).await, Err(EntDbError::Refus(RefusMetier::Invalide, _))));
    let d1 = deposer(&ent, etab, compta, social.id, cast.eleve_lea_id, "internat", 70_000).await.unwrap();
    assert!(d1.reference.starts_with("FS-") && d1.reference.len() == 13);
    assert!(matches!(deposer(&ent, etab, compta, social.id, cast.eleve_lea_id, "scolarite", 100).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    let d2 = deposer(&ent, etab, compta, social.id, cast.eleve_tom_id, "scolarite", 60_000).await.unwrap();

    // Pas d'accord sans passage en commission ; version lue obligatoire.
    let accord = |version, m| AccorderDemande { version, montant_accorde_centimes: m };
    assert!(matches!(ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d1.id, accord(1, 1000)).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    assert!(matches!(ent.bourses_fonds_demande_commission_for_actor(etab, compta, "compta", d1.id, GesteVersion { version: 9 }).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    let d1 = ent.bourses_fonds_demande_commission_for_actor(etab, compta, "compta", d1.id, GesteVersion { version: 1 }).await.unwrap();
    let d2 = ent.bourses_fonds_demande_commission_for_actor(etab, compta, "compta", d2.id, GesteVersion { version: 1 }).await.unwrap();

    // La commission ne lit ni l'élève ni son nom : la sérialisation ne contient aucune identité.
    let vue = ent.bourses_fonds_commission_for_actor(etab, compta, "compta", social.id, None).await.unwrap();
    assert_eq!(vue.len(), 2);
    let texte = serde_json::to_string(&vue).unwrap();
    for interdit in ["eleve", "nom", "prenom", &cast.eleve_lea_id.to_string(), &cast.eleve_tom_id.to_string()] {
        assert!(!texte.contains(interdit), "la vue de la commission ne doit pas contenir « {interdit} »");
    }
    // Droit de lecture de la commission : jamais la famille.
    assert!(matches!(ent.bourses_fonds_commission_for_actor(etab, cast.parent_lea.user_id, "parent", social.id, None).await, Err(EntDbError::Forbidden)));

    // Accord : jamais plus que demandé ; plafond tenu (70 000 accordés, 60 000 demandés mais 30 000 de reste).
    assert!(matches!(ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d1.id, accord(2, 70_001)).await, Err(EntDbError::Refus(RefusMetier::Invalide, _))));
    let d1 = ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d1.id, accord(2, 70_000)).await.unwrap();
    assert_eq!((d1.statut.as_str(), d1.montant_accorde_centimes), ("accordee", Some(70_000)));
    assert!(matches!(ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d2.id, accord(2, 60_000)).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    // La base refuse aussi, sans passer par le service.
    assert!(sqlx::query("UPDATE brs_fonds_demande SET statut = 'accordee', montant_accorde_centimes = 60000, decide_par = $2, decide_le = now(), version = version + 1 WHERE id = $1")
        .bind(d2.id).bind(compta).execute(ent.pool_verif()).await.is_err());
    let d2 = ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d2.id, accord(2, 30_000)).await.unwrap();
    assert_eq!(d2.montant_accorde_centimes, Some(30_000));
    let f = ent.bourses_fonds_for_actor(etab, compta, "compta").await.unwrap().into_iter().find(|f| f.id == social.id).unwrap();
    assert_eq!((f.accorde_centimes, f.reste_centimes, f.en_attente_centimes), (100_000, 0, 0));

    // Le plafond ne descend pas sous l'accordé, il peut monter.
    assert!(matches!(ent.bourses_fonds_plafond_for_actor(etab, compta, "compta", social.id, AjusterPlafond { plafond_annuel_centimes: 99_999 }).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    assert!(sqlx::query("UPDATE brs_fonds SET plafond_annuel_centimes = 1 WHERE id = $1").bind(social.id).execute(ent.pool_verif()).await.is_err());
    assert_eq!(ent.bourses_fonds_plafond_for_actor(etab, compta, "compta", social.id, AjusterPlafond { plafond_annuel_centimes: 120_000 }).await.unwrap().reste_centimes, 20_000);

    // Une demande décidée ne change plus ; refus et annulation exigent un motif codé connu.
    assert!(matches!(ent.bourses_fonds_demande_annuler_for_actor(etab, compta, "compta", d1.id, MotiverDemande { version: 3, motif_code: "doublon".into() }).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    let d3 = deposer(&ent, etab, compta, social.id, cast.eleve_lea_id, "autre", 5_000).await.unwrap();
    assert!(matches!(ent.bourses_fonds_demande_refuser_for_actor(etab, compta, "compta", d3.id, MotiverDemande { version: 1, motif_code: "trop riche".into() }).await, Err(EntDbError::Refus(RefusMetier::Invalide, _))));
    let d3 = ent.bourses_fonds_demande_refuser_for_actor(etab, compta, "compta", d3.id, MotiverDemande { version: 1, motif_code: "plafond_du_fonds".into() }).await.unwrap();
    assert_eq!((d3.statut.as_str(), d3.motif_libelle.as_deref()), ("refusee", Some("Plafond du fonds atteint")));

    // Historique en ajout seul ; aucune suppression.
    let h = ent.bourses_fonds_demande_historique_for_actor(etab, compta, "compta", d1.id).await.unwrap();
    assert_eq!(h.iter().map(|x| x.geste.as_str()).collect::<Vec<_>>(), ["depot", "commission", "accord"]);
    assert!(sqlx::query("DELETE FROM brs_fonds_historique WHERE demande_id = $1").bind(d1.id).execute(ent.pool_verif()).await.is_err());
    assert!(sqlx::query("DELETE FROM brs_fonds_demande WHERE id = $1").bind(d1.id).execute(ent.pool_verif()).await.is_err());
    assert!(sqlx::query("DELETE FROM brs_fonds WHERE id = $1").bind(social.id).execute(ent.pool_verif()).await.is_err());
}
