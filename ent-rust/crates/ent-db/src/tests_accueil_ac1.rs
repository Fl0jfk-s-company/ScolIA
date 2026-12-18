//! Socle 14, lot AC1 : avis à la personne visitée (consommateur `ac1.accueil_avis`) et export CSV du registre, contre la
//! base locale (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés en local.
//!
//! | Règle | Test |
//! |---|---|
//! | R-AC7 avis sans nom, rejouable, rien pour un service ou une visite repartie | `avis_a_la_personne_visitee` |
//! | R-AC8 CSV : droits, formules neutralisées, journal, anonymisées | `csv_du_registre` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{Duration, NaiveDate, Utc};
use ent_types::accueil::*;
use uuid::Uuid;

fn saisie(nom: &str, visite: Option<Uuid>, service: Option<&str>) -> VisiteSaisieDto {
    VisiteSaisieDto {
        nom: nom.into(),
        prenom: "Alix".into(),
        organisme: None,
        motif: "parent".into(),
        visite_user_id: visite,
        service_visite: service.map(str::to_string),
        badge_numero: None,
        piece_verifiee: false,
        nb_accompagnants: 0,
    }
}

async fn avis(ent: &PgEnt, etab: Uuid, user: Uuid) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT titre, corps FROM ent_notification WHERE etablissement_id = $1 AND kind = 'accueil_visiteur' \
           AND destinataire_user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

async fn distribuer(ent: &PgEnt, etab: Uuid) {
    crate::tests_notifications_n1::distribuer(ent, etab).await;
}

#[tokio::test]
async fn avis_a_la_personne_visitee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, prof) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.prof.user_id,
    );
    let maintenant = Utc::now();
    let attendu = avis(&ent, etab, prof).await.len();
    let v = ent
        .enregistrer_visite_a(
            etab,
            acc,
            "accueil",
            &saisie("Madame Secret", Some(prof), None),
            maintenant,
        )
        .await
        .unwrap();
    // Une visite d'un service : aucun avis. Une visite déjà repartie avant le traitement : aucun avis.
    ent.enregistrer_visite_a(
        etab,
        acc,
        "accueil",
        &saisie("Service Secret", None, Some("Secrétariat")),
        maintenant,
    )
    .await
    .unwrap();
    let partie = ent
        .enregistrer_visite_a(
            etab,
            acc,
            "accueil",
            &saisie("Partie Secret", Some(prof), None),
            maintenant,
        )
        .await
        .unwrap();
    ent.enregistrer_depart_visite_a(
        etab,
        acc,
        "accueil",
        partie.id,
        &VisiteDepartDto::default(),
        maintenant,
    )
    .await
    .unwrap();
    distribuer(&ent, etab).await;
    let lus = avis(&ent, etab, prof).await;
    assert_eq!(lus.len(), attendu + 1, "{lus:?}");
    let texte = format!("{lus:?}");
    assert!(texte.contains("Un parent vous attend à l'accueil."));
    assert!(!texte.contains("Secret") && !texte.contains("Alix"));
    // Rejeu : la distribution ne produit pas de doublon.
    distribuer(&ent, etab).await;
    assert_eq!(avis(&ent, etab, prof).await.len(), attendu + 1);
    let _ = v;
}

#[tokio::test]
async fn csv_du_registre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, dir) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.direction.user_id,
    );
    let jour = NaiveDate::from_ymd_opt(2026, 3, 20).unwrap();
    let t = chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 3, 20, 9, 0, 0).unwrap();
    ent.enregistrer_visite_a(
        etab,
        acc,
        "accueil",
        &saisie("=SOMME(A1)", None, Some("Secrétariat")),
        t,
    )
    .await
    .unwrap();
    ent.enregistrer_visite_a(
        etab,
        acc,
        "accueil",
        &saisie("Dupont, \"Jr\"", None, Some("Direction")),
        t + Duration::hours(1),
    )
    .await
    .unwrap();
    // L'accueil ne relit pas le registre.
    assert!(matches!(
        ent.registre_visites_csv_a(etab, acc, "accueil", jour, jour, t)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let avant: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_accueil_lecture WHERE etablissement_id = $1 AND objet = 'registre'")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let csv = ent
        .registre_visites_csv_a(etab, dir, "direction", jour, jour, t)
        .await
        .unwrap();
    assert!(csv.starts_with("arrivee_utc,depart_utc,motif,nom,"));
    assert!(
        csv.contains("\"'=SOMME(A1)\""),
        "formule neutralisée : {csv}"
    );
    assert!(
        csv.contains("\"Dupont, \"\"Jr\"\"\""),
        "guillemets doublés : {csv}"
    );
    assert!(csv.contains("\"2026-03-20T09:00:00Z\""));
    let apres: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_accueil_lecture WHERE etablissement_id = $1 AND objet = 'registre'")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(apres, avant + 1);
}
