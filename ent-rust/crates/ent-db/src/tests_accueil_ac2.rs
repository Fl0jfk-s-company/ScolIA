//! Socle 14, lot AC2 « remise d'un élève à une personne » contre la base locale (feature `labo`) ; sans
//! `ENT_DATABASE_URL`, scénarios ignorés en local. L'instant est fourni à chaque commande.
//!
//! | Règle | Test |
//! |---|---|
//! | R-AC9 verdict du socle 4 (titulaire, autorisée, inconnue, interdite) | `verdicts_et_liste` |
//! | R-AC10 pièce vue obligatoire | `piece_obligatoire` |
//! | R-AC11 refus enregistré, jamais de motif, ajout seul | `refus_trace_et_ajout_seul` |
//! | Droits, motif, élève ou personne inconnus | `droits_et_refus_de_forme` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{NaiveDate, TimeZone, Utc};
use domain_eleve::DomainError;
use ent_types::accueil::*;
use uuid::Uuid;

const ACC: &str = "accueil";

fn t() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 10, 14, 0, 0).unwrap()
}

fn saisie(eleve: Uuid, personne: Uuid, piece: bool) -> RemiseSaisieDto {
    RemiseSaisieDto {
        eleve_id: eleve,
        personne_id: personne,
        motif: "fin_de_journee".into(),
        piece_verifiee: piece,
    }
}

async fn personne_du_lien(ent: &PgEnt, etab: Uuid, eleve: Uuid, user: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn nouvelle_personne(ent: &PgEnt, etab: Uuid, nom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, source) VALUES ($1,$2,$3,'Test','saisie')")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

fn est_interdit(r: &Result<RemiseDto, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _)))
}

#[tokio::test]
async fn verdicts_et_liste() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, eleve) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.eleve_lea_id,
    );
    let parent = personne_du_lien(&ent, etab, eleve, cast.parent_lea.user_id).await;
    let inconnue = nouvelle_personne(&ent, etab, "Inconnue").await;
    let grand_parent = nouvelle_personne(&ent, etab, "Grandparent").await;
    sqlx::query(
        "INSERT INTO ent_eleve_contact_urgence (id, etablissement_id, eleve_id, personne_id, relation, peut_recuperer, statut) \
         VALUES ($1,$2,$3,$4,'grand-parent',true,'valide')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(grand_parent)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let l = ent
        .personnes_autorisees_a(etab, acc, ACC, eleve, t())
        .await
        .unwrap();
    assert!(l
        .autorisees
        .iter()
        .any(|p| p.personne_id == grand_parent && p.relation.as_deref() == Some("grand-parent")));
    assert!(l.autorisees.iter().all(|p| p.personne_id != inconnue));
    assert!(l.interdites.is_empty() && !l.interdiction_sans_cible);
    // Remise au grand-parent : enregistrée.
    let r = ent
        .remettre_eleve_a(etab, acc, ACC, &saisie(eleve, grand_parent, true), t())
        .await
        .unwrap();
    assert_eq!(
        (r.issue.as_str(), r.verdict.as_str()),
        ("remis", "autorisee")
    );
    // Personne inconnue : refusée et tracée.
    assert!(est_interdit(
        &ent.remettre_eleve_a(etab, acc, ACC, &saisie(eleve, inconnue, true), t())
            .await
    ));
    // Interdiction nominative du parent : sort de la liste, remise refusée.
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par) \
         VALUES ($1,$2,$3,$4,ARRAY['remise'],'decision_justice','Appeler la direction','2026-01-01',$5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(parent)
    .bind(cast.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let l = ent
        .personnes_autorisees_a(etab, acc, ACC, eleve, t())
        .await
        .unwrap();
    assert!(l.autorisees.iter().all(|p| p.personne_id != parent));
    assert!(l.interdites.iter().any(|p| p.personne_id == parent));
    assert!(est_interdit(
        &ent.remettre_eleve_a(etab, acc, ACC, &saisie(eleve, parent, true), t())
            .await
    ));
    // Interdiction sans personne identifiée : plus personne ne peut prendre l'élève.
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_libelle, objet, fondement, consigne, du, decide_par) \
         VALUES ($1,$2,$3,'Inconnu',ARRAY['remise'],'decision_etablissement','Appeler la direction','2026-01-01',$4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(cast.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let l = ent
        .personnes_autorisees_a(etab, acc, ACC, eleve, t())
        .await
        .unwrap();
    assert!(l.interdiction_sans_cible);
    assert!(est_interdit(
        &ent.remettre_eleve_a(etab, acc, ACC, &saisie(eleve, grand_parent, true), t())
            .await
    ));
}

#[tokio::test]
async fn piece_obligatoire() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, eleve) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.eleve_tom_id,
    );
    let gp = nouvelle_personne(&ent, etab, "SansPiece").await;
    sqlx::query(
        "INSERT INTO ent_eleve_contact_urgence (id, etablissement_id, eleve_id, personne_id, relation, peut_recuperer, statut) \
         VALUES ($1,$2,$3,$4,'oncle',true,'valide')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(gp)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let r = ent
        .remettre_eleve_a(etab, acc, ACC, &saisie(eleve, gp, false), t())
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{r:?}"
    );
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_accueil_remise WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0, "rien d'enregistré sans pièce vue");
    assert!(ent
        .remettre_eleve_a(etab, acc, ACC, &saisie(eleve, gp, true), t())
        .await
        .is_ok());
}

#[tokio::test]
async fn refus_trace_et_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, dir, eleve) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.direction.user_id,
        cast.eleve_ron_id.unwrap_or(cast.eleve_tom_id),
    );
    let inconnue = nouvelle_personne(&ent, etab, "Refusee").await;
    assert!(est_interdit(
        &ent.remettre_eleve_a(etab, acc, ACC, &saisie(eleve, inconnue, true), t())
            .await
    ));
    let jour = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
    let l = ent
        .lister_remises_a(etab, dir, "direction", jour, jour, t())
        .await
        .unwrap();
    let ligne = l
        .iter()
        .find(|r| r.personne_id == inconnue)
        .expect("refus tracé");
    assert_eq!(
        (ligne.issue.as_str(), ligne.verdict.as_str()),
        ("refuse", "non_autorisee")
    );
    // L'événement ne porte ni nom ni motif d'interdiction ; l'élève est dans l'enveloppe.
    let evts: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'accueil.remise_refusee'",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(!evts.is_empty());
    assert!(!evts.iter().any(|e| e.to_string().contains("Refusee")));
    // L'accueil ne relit pas ; ajout seul garanti par la base.
    assert!(matches!(
        ent.lister_remises_a(etab, acc, ACC, jour, jour, t()).await,
        Err(EntDbError::Forbidden)
    ));
    for sql in [
        "UPDATE ent_accueil_remise SET motif = 'autre'",
        "DELETE FROM ent_accueil_remise",
        "TRUNCATE ent_accueil_remise",
    ] {
        assert!(
            sqlx::query(sql).execute(ent.pool_verif()).await.is_err(),
            "{sql}"
        );
    }
}

#[tokio::test]
async fn droits_et_refus_de_forme() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, eleve) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.eleve_lea_id,
    );
    let p = nouvelle_personne(&ent, etab, "Forme").await;
    for (u, r) in [
        (cast.prof.user_id, "prof"),
        (cast.parent_lea.user_id, "parent"),
    ] {
        assert!(matches!(
            ent.remettre_eleve_a(etab, u, r, &saisie(eleve, p, true), t())
                .await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.personnes_autorisees_a(etab, u, r, eleve, t()).await,
            Err(EntDbError::Forbidden)
        ));
    }
    let mut b = saisie(eleve, p, true);
    b.motif = "inconnu".into();
    assert!(matches!(
        ent.remettre_eleve_a(etab, acc, ACC, &b, t()).await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        ent.remettre_eleve_a(etab, acc, ACC, &saisie(Uuid::new_v4(), p, true), t())
            .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    assert!(matches!(
        ent.remettre_eleve_a(etab, acc, ACC, &saisie(eleve, Uuid::new_v4(), true), t())
            .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
}
