#![cfg(feature = "labo")]
//! Socle 4, lot A4a : qualité juridique d'un lien, décisions sur l'autorité (aperçu, pièce exigée, motif scellé, ajout seul), fin de
//! lien. Test d'intégration contre la base locale (migration 4002).

use ent_auth::Role;
use ent_db::{EntDbError, PgEnt, RefusMetier};
use ent_types::dossier_liens_juridiques::*;
use sqlx::PgPool;
use uuid::Uuid;

struct Labo {
    ent: PgEnt,
    pool: PgPool,
    etab: Uuid,
    direction: Uuid,
    prof: Uuid,
}

async fn labo() -> Option<Labo> {
    let url = ent_db::url_base_de_test()?;
    let ent = PgEnt::connect(&url).await.expect("connexion");
    ent.migrate().await.expect("migrations");
    let pool = PgPool::connect(&url).await.expect("pool");
    let cast = ent.seed_labo_cast().await.expect("jeu de labo");
    Some(Labo {
        ent,
        pool,
        etab: cast.etablissement_id,
        direction: cast.direction.user_id,
        prof: cast.prof.user_id,
    })
}

fn refus<T>(r: &Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::SaisieInvalide(_) | EntDbError::Refus(RefusMetier::Conflit, _))
    )
}

async fn eleve_et_liens(l: &Labo) -> (Uuid, Uuid, Uuid) {
    let eleve = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at)
         VALUES ($1,$2,'Lien','Test','preinscrit', now(), now())",
    )
    .bind(eleve)
    .bind(l.etab)
    .execute(&l.pool)
    .await
    .unwrap();
    let mut ids = Vec::new();
    for nom in ["Mere", "Pere"] {
        let p = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, source) VALUES ($1,$2,$3,'Lien','saisie')")
            .bind(p)
            .bind(l.etab)
            .bind(nom)
            .execute(&l.pool)
            .await
            .unwrap();
        let lien = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, autorite_parentale, peut_autoriser_sorties)
             VALUES ($1,$2,$3,$4,'mere',true,true)",
        )
        .bind(lien)
        .bind(l.etab)
        .bind(eleve)
        .bind(p)
        .execute(&l.pool)
        .await
        .unwrap();
        ids.push(lien);
    }
    (eleve, ids[0], ids[1])
}

fn corps(q: &str, piece: Option<&str>, apercu: bool) -> DecisionAutoriteBody {
    DecisionAutoriteBody {
        qualite: q.into(),
        effet_du: None,
        reference_piece: piece.map(Into::into),
        motif: "Jugement du juge aux affaires familiales".into(),
        apercu,
        correction: false,
    }
}

#[tokio::test]
async fn decision_sur_l_autorite_de_bout_en_bout() {
    let Some(l) = labo().await else {
        return;
    };
    let dir = (l.direction, Role::Direction.as_str());
    let (_eleve, mere, pere) = eleve_et_liens(&l).await;

    // Un enseignant ne décide pas.
    assert!(l
        .ent
        .lien_decision_for_actor(
            l.etab,
            l.prof,
            Role::Prof.as_str(),
            pere,
            &corps("autorite_retiree", Some("RG 1"), false)
        )
        .await
        .is_err());
    // Qualité inconnue, pièce manquante, même qualité : refus.
    let r = l
        .ent
        .lien_decision_for_actor(l.etab, dir.0, dir.1, pere, &corps("roi", None, false))
        .await;
    assert!(refus(&r), "{r:?}");
    assert!(refus(
        &l.ent
            .lien_decision_for_actor(
                l.etab,
                dir.0,
                dir.1,
                pere,
                &corps("autorite_retiree", None, false)
            )
            .await
    ));
    assert!(refus(
        &l.ent
            .lien_decision_for_actor(
                l.etab,
                dir.0,
                dir.1,
                pere,
                &corps("titulaire_conjoint", None, false)
            )
            .await
    ));

    // Aperçu : effets calculés, rien d'écrit.
    let ap = l
        .ent
        .lien_decision_for_actor(
            l.etab,
            dir.0,
            dir.1,
            pere,
            &corps("autorite_retiree", Some("RG 24/001"), true),
        )
        .await
        .unwrap();
    assert!(!ap.enregistree);
    assert!(ap.effets.contains(&"autorite_retiree".to_string()));
    assert!(ap.effets.contains(&"sorties_retirees".to_string()));
    assert!(!ap.effets.contains(&"aucun_titulaire_restant".to_string()));
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_eleve_lien_decision WHERE lien_id = $1")
            .bind(pere)
            .fetch_one(&l.pool)
            .await
            .unwrap();
    assert_eq!(n, 0);

    // Décision réelle : projection sur l'autorité, sorties retirées.
    let d = l
        .ent
        .lien_decision_for_actor(
            l.etab,
            dir.0,
            dir.1,
            pere,
            &corps("autorite_retiree", Some("RG 24/001"), false),
        )
        .await
        .unwrap();
    assert!(d.enregistree);
    let (aut, sorties, q): (bool, bool, Option<String>) =
        sqlx::query_as("SELECT autorite_parentale, peut_autoriser_sorties, qualite FROM ent_eleve_lien WHERE id = $1")
            .bind(pere)
            .fetch_one(&l.pool)
            .await
            .unwrap();
    assert!(!aut && !sorties);
    assert_eq!(q.as_deref(), Some("autorite_retiree"));

    // Retirer aussi l'autre : l'effet « aucun titulaire » est signalé, la décision reste possible.
    let ap2 = l
        .ent
        .lien_decision_for_actor(
            l.etab,
            dir.0,
            dir.1,
            mere,
            &corps("sans_autorite", None, true),
        )
        .await
        .unwrap();
    assert!(ap2.effets.contains(&"aucun_titulaire_restant".to_string()));

    // Historique : le motif est scellé en base, ouvert pour la direction (F4), fermé pour qui n'a pas F4.
    let (scelle,): (String,) =
        sqlx::query_as("SELECT motif_scelle FROM ent_eleve_lien_decision WHERE lien_id = $1")
            .bind(pere)
            .fetch_one(&l.pool)
            .await
            .unwrap();
    assert!(!scelle.contains("juge"));
    let h = l
        .ent
        .lien_decisions_for_actor(l.etab, dir.0, dir.1, pere)
        .await
        .unwrap();
    assert_eq!(h.qualite_courante, "autorite_retiree");
    assert_eq!(h.decisions.len(), 1);
    assert_eq!(h.decisions[0].reference_piece.as_deref(), Some("RG 24/001"));
    if !h.motifs_masques {
        assert!(h.decisions[0]
            .motif
            .as_deref()
            .unwrap_or("")
            .contains("juge"));
    }

    // Ajout seul : ni modification ni suppression.
    assert!(sqlx::query(
        "UPDATE ent_eleve_lien_decision SET nature = 'correction' WHERE lien_id = $1"
    )
    .bind(pere)
    .execute(&l.pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_eleve_lien_decision WHERE lien_id = $1")
            .bind(pere)
            .execute(&l.pool)
            .await
            .is_err()
    );

    // Événement sans motif ni pièce.
    let (charge,): (String,) = sqlx::query_as(
        "SELECT payload::text FROM ent_metier_event WHERE type = 'lien.qualite_changee' ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&l.pool)
    .await
    .unwrap();
    assert!(!charge.contains("juge") && !charge.contains("RG 24"));

    // Fin de lien.
    let f = l
        .ent
        .lien_clore_for_actor(l.etab, dir.0, dir.1, mere, &CloreLienBody::default())
        .await
        .unwrap();
    assert!(f.enregistree);
    let (fin,): (Option<chrono::NaiveDate>,) =
        sqlx::query_as("SELECT date_fin FROM ent_eleve_lien WHERE id = $1")
            .bind(mere)
            .fetch_one(&l.pool)
            .await
            .unwrap();
    assert!(fin.is_some());
    // Lien terminé : plus de décision (fin rétroactive d'un jour).
    let (jour,): (chrono::NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
        .bind(l.etab)
        .fetch_one(&l.pool)
        .await
        .unwrap();
    let hier = jour - chrono::Duration::days(3);
    sqlx::query("UPDATE ent_eleve_lien SET date_fin = $2 WHERE id = $1")
        .bind(mere)
        .bind(hier)
        .execute(&l.pool)
        .await
        .unwrap();
    assert!(refus(
        &l.ent
            .lien_decision_for_actor(
                l.etab,
                dir.0,
                dir.1,
                mere,
                &corps("tuteur", Some("O 1"), false)
            )
            .await
    ));
    // Pas de prolongation par une fin.
    assert!(refus(
        &l.ent
            .lien_clore_for_actor(
                l.etab,
                dir.0,
                dir.1,
                mere,
                &CloreLienBody {
                    date_fin: Some(hier + chrono::Duration::days(1))
                }
            )
            .await
    ));
    // Correction sans décision antérieure refusée ; lien de l'élève majeur : aucune autorité.
    let (_e2, l1, _l2) = eleve_et_liens(&l).await;
    let mut c = corps("sans_autorite", None, false);
    c.correction = true;
    assert!(refus(
        &l.ent
            .lien_decision_for_actor(l.etab, dir.0, dir.1, l1, &c)
            .await
    ));
    sqlx::query("UPDATE ent_eleve_lien SET lien = 'eleve_majeur' WHERE id = $1")
        .bind(l1)
        .execute(&l.pool)
        .await
        .unwrap();
    assert!(refus(
        &l.ent
            .lien_decision_for_actor(
                l.etab,
                dir.0,
                dir.1,
                l1,
                &corps("tuteur", Some("O 2"), false)
            )
            .await
    ));
    assert!(refus(
        &l.ent
            .lien_clore_for_actor(l.etab, dir.0, dir.1, l1, &CloreLienBody::default())
            .await
    ));
}
