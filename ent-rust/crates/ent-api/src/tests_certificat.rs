//! La route du certificat de scolarité : refusée sans session et sans droit ; elle dit si la famille le reçoit en ligne.

use super::*;
use crate::tests_l3::{appel, etat, inscrire};
use axum::http::StatusCode;
use domain_eleve::CreateEleve;
use uuid::Uuid;

#[tokio::test]
async fn certificat_refus_sans_droit_et_depot_annonce_seulement_avec_un_compte() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let pool = sqlx::PgPool::connect(&crate::tests_l3::url_locale().expect("ENT_DATABASE_URL"))
        .await
        .unwrap();
    // Le certificat porte le nom de l'établissement : il lui faut une existence.
    sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, 'Collège Test') ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(format!("certif-{}", etab.simple()))
        .execute(&pool)
        .await
        .unwrap();
    let dir = inscrire(&app, etab, "direction").await;
    let prof = inscrire(&app, etab, "prof").await;
    let famille = inscrire(&app, etab, "parent").await;
    let jour = domain_eleve::horloge::jour_paris();
    let eleve = ent
        .create_eleve(CreateEleve {
            etablissement_id: etab,
            nom: format!("Certif{}", Uuid::new_v4().simple()),
            prenom: "Lou".into(),
            ine: None,
            sexe: None,
            date_naissance: chrono::NaiveDate::from_ymd_opt(2013, 3, 14),
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: Some(jour - chrono::Duration::days(100)),
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id;
    let uri = format!("/documents/certificats-scolarite/{eleve}");

    let (st, _) = appel(&app, "POST", &uri, None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    for c in [&prof, &famille] {
        let (st, _) = appel(&app, "POST", &uri, Some(&c.jeton), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }
    // Sans aucun responsable, rien n'est émis.
    let (st, _) = appel(&app, "POST", &uri, Some(&dir.jeton), None).await;
    assert_eq!(st, StatusCode::CONFLICT);

    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom) VALUES ($1, $2, 'Certif', 'Camille')")
        .bind(personne)
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien) VALUES (gen_random_uuid(), $1, $2, $3, 'mere')")
        .bind(etab)
        .bind(eleve)
        .bind(personne)
        .execute(&pool)
        .await
        .unwrap();
    let (st, b) = appel(&app, "POST", &uri, Some(&dir.jeton), None).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["depose"], false, "la mère n'a pas de compte");

    for sql in [
        "UPDATE ent_personne SET user_id = $1 WHERE id = $2",
        "UPDATE ent_eleve_lien SET user_id = $1 WHERE personne_id = $2",
    ] {
        sqlx::query(sql)
            .bind(famille.id)
            .bind(personne)
            .execute(&pool)
            .await
            .unwrap();
    }
    let (st, b) = appel(&app, "POST", &uri, Some(&dir.jeton), None).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["depose"], true);
}
