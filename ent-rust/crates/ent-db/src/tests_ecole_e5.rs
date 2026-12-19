//! Socle 50, lot E50-5 : équipe d'une classe et portée « ma classe », contre la base locale (feature `labo`).

use super::*;
use crate::tests_ecole_e0::{classe, saisie, site};
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use uuid::Uuid;

fn lundi_passe() -> NaiveDate {
    let mut j = domain_eleve::horloge::jour_paris() - Duration::days(1);
    while j.weekday() != Weekday::Mon {
        j -= Duration::days(1);
    }
    j
}

fn membre(user: Uuid, f: &str, du: NaiveDate, au: Option<NaiveDate>) -> MembreEquipeSaisi {
    MembreEquipeSaisi { user_id: user, fonction: f.into(), du, au }
}

#[tokio::test]
async fn portee_ma_classe_pour_le_professeur_des_ecoles() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (direction, titulaire, autre, remplacante) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire")).await.unwrap();
    let c = classe(&ent, etab, s).await;
    let lundi = lundi_passe();
    let debut = lundi - Duration::days(30);

    // Seule la gestion du référentiel affecte ; fonction et dates contrôlées ; classe hors école refusée.
    assert!(matches!(ent.ecole_equipe_affecter_for_actor(etab, "prof", titulaire, c, membre(titulaire, "titulaire", debut, None)).await, Err(EntDbError::Forbidden)));
    assert!(ent.ecole_equipe_affecter_for_actor(etab, "direction", direction, c, membre(titulaire, "directeur", debut, None)).await.is_err());
    assert!(ent.ecole_equipe_affecter_for_actor(etab, "direction", direction, c, membre(titulaire, "titulaire", debut, Some(debut - Duration::days(1)))).await.is_err());
    assert!(ent.ecole_equipe_affecter_for_actor(etab, "direction", direction, Uuid::new_v4(), membre(titulaire, "titulaire", debut, None)).await.is_err());

    // Avant affectation, le professeur n'a aucune portée sur la classe.
    assert!(matches!(ent.ecole_appel_ouvrir_for_actor(etab, "prof", titulaire, c, lundi, "matin").await, Err(EntDbError::Forbidden)));
    let m = ent.ecole_equipe_affecter_for_actor(etab, "direction", direction, c, membre(titulaire, "titulaire", debut, None)).await.unwrap();
    // Un seul titulaire à la fois, mais remplaçante et ATSEM s'ajoutent.
    assert!(matches!(ent.ecole_equipe_affecter_for_actor(etab, "direction", direction, c, membre(autre, "titulaire", debut, None)).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    ent.ecole_equipe_affecter_for_actor(etab, "direction", direction, c, membre(remplacante, "remplacant", debut, Some(debut + Duration::days(5)))).await.unwrap();
    ent.ecole_equipe_affecter_for_actor(etab, "direction", direction, c, membre(autre, "atsem", debut, None)).await.unwrap();
    assert_eq!(ent.ecole_equipe_lister(etab, "direction", c).await.unwrap().len(), 3);
    assert!(matches!(ent.ecole_equipe_lister(etab, "parent", c).await, Err(EntDbError::Forbidden)));

    // Le titulaire fait l'appel et écrit le cahier journal de sa classe ; ni l'ATSEM, ni la remplaçante hors dates,
    // ni un professeur non affecté.
    let a = ent.ecole_appel_ouvrir_for_actor(etab, "prof", titulaire, c, lundi, "matin").await.unwrap();
    assert!(matches!(ent.ecole_appel_ouvrir_for_actor(etab, "prof", autre, c, lundi, "matin").await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.ecole_appel_ouvrir_for_actor(etab, "prof", remplacante, c, lundi, "matin").await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.ecole_appel_saisir_for_actor(etab, "prof", remplacante, a.id, &[]).await, Err(EntDbError::Forbidden) | Err(EntDbError::Refus(..))));
    ent.ecole_cahier_journal_ecrire_for_actor(
        etab, "prof", titulaire, c, lundi,
        &[EntreeCahierSaisie { demi_journee: "matin".into(), domaine: "francais".into(), contenu: "Lecture".into() }],
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.ecole_cahier_journal_ecrire_for_actor(etab, "prof", autre, c, lundi, &[EntreeCahierSaisie { demi_journee: "matin".into(), domaine: "arts".into(), contenu: "x".into() }]).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent.ecole_cahier_journal_lire(etab, "prof", titulaire, c, lundi).await.unwrap().is_some());
    assert!(matches!(ent.ecole_cahier_journal_lire(etab, "prof", autre, c, lundi).await, Err(EntDbError::Forbidden)));
    // La direction garde sa portée d'établissement.
    ent.ecole_appel_ouvrir_for_actor(etab, "direction", direction, c, lundi, "apres_midi").await.unwrap();

    // Annulée, l'affectation ne donne plus rien ; une seconde annulation est refusée ; la ligne reste (jamais supprimée).
    assert!(matches!(ent.ecole_equipe_annuler_for_actor(etab, "prof", titulaire, m.id).await, Err(EntDbError::Forbidden)));
    ent.ecole_equipe_annuler_for_actor(etab, "direction", direction, m.id).await.unwrap();
    assert!(matches!(ent.ecole_equipe_annuler_for_actor(etab, "direction", direction, m.id).await, Err(EntDbError::Refus(RefusMetier::Conflit, _))));
    assert!(matches!(ent.ecole_appel_ouvrir_for_actor(etab, "prof", titulaire, c, lundi, "matin").await, Err(EntDbError::Forbidden)));
    assert!(sqlx::query("DELETE FROM ent_ecole_classe_equipe WHERE id = $1").bind(m.id).execute(ent.pool_verif()).await.is_err());
}
