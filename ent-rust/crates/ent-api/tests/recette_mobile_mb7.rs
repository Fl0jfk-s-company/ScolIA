//! Socle 11, lot MB7 : baux hors ligne, purge à distance, déclaration de perte, parc et plafonds, contre le routeur
//! réel et PostgreSQL local de test (mêmes variables que `recette_mobile_mb0.rs` ; sans base : SKIP).

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;

use axum::http::StatusCode;
use harness::*;
use serde_json::json;
use uuid::Uuid;

use Acteur::*;

macro_rules! monde_ou_skip {
    () => {
        match monde() {
            Some(m) => m,
            None => return eprintln!("SKIP : pas de base de test"),
        }
    };
}

async fn base() -> sqlx::PgPool {
    let url = std::env::var("ENT_DATABASE_URL").expect("ENT_DATABASE_URL");
    sqlx::PgPool::connect(&url)
        .await
        .expect("connexion de vérification")
}

fn bail(profil: &str, n: i32) -> serde_json::Value {
    json!({"profil": profil, "nb_personnes": n})
}

/// Un bail est accordé avec une fin, renouvelé sans doublon, rendu ; l'établissement peut couper un profil.
#[test]
fn bail_accorde_renouvele_rendu_et_coupe_par_la_direction() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let prof = Some(m.jeton(Prof));
        let a = m
            .appel("POST", "/mobile/baux", prof, Some(&bail("appel.jour", 28)))
            .await;
        assert_eq!(a.statut, StatusCode::CREATED, "{}", a.texte);
        assert_eq!(a.json["sensibilite"], "C2");
        let id = a.json["id"].as_str().expect("id").to_string();
        let b = m
            .appel("POST", "/mobile/baux", prof, Some(&bail("appel.jour", 30)))
            .await;
        assert_eq!(
            b.json["id"], a.json["id"],
            "renouvellement, pas un second bail"
        );
        let liste = m.appel("GET", "/mobile/baux", prof, None).await;
        assert_eq!(
            liste
                .json
                .as_array()
                .unwrap()
                .iter()
                .filter(|x| x["profil"] == "appel.jour")
                .count(),
            1
        );
        // Le bail d'un autre ne se rend pas.
        let autre = m
            .appel(
                "POST",
                &format!("/mobile/baux/{id}/rendu"),
                Some(m.jeton(Cpe)),
                None,
            )
            .await;
        assert_eq!(autre.statut, StatusCode::NOT_FOUND);
        let rendu = m
            .appel("POST", &format!("/mobile/baux/{id}/rendu"), prof, None)
            .await;
        assert_eq!(rendu.statut, StatusCode::NO_CONTENT, "{}", rendu.texte);

        let inconnu = m
            .appel("POST", "/mobile/baux", prof, Some(&bail("tout", 1)))
            .await;
        assert_eq!(
            inconnu.statut,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            inconnu.texte
        );

        // Profils : réservés à la direction ; jamais au-delà du plafond.
        let interdit = m.appel("GET", "/mobile/parc/profils", prof, None).await;
        assert_eq!(interdit.statut, StatusCode::FORBIDDEN, "{}", interdit.texte);
        let dir = Some(m.jeton(Direction));
        let trop = m
            .appel(
                "PUT",
                "/mobile/parc/profils",
                dir,
                Some(&json!({"profil": "cahier.brouillon", "duree_max_min": 999_999})),
            )
            .await;
        assert_eq!(
            trop.statut,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            trop.texte
        );
        let coupe = m
            .appel(
                "PUT",
                "/mobile/parc/profils",
                dir,
                Some(&json!({"profil": "cahier.brouillon", "desactive": true})),
            )
            .await;
        assert_eq!(coupe.statut, StatusCode::NO_CONTENT, "{}", coupe.texte);
        let refuse = m
            .appel(
                "POST",
                "/mobile/baux",
                prof,
                Some(&bail("cahier.brouillon", 0)),
            )
            .await;
        assert_eq!(
            refuse.statut,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            refuse.texte
        );
    });
}

/// La direction ordonne l'effacement ; seul le téléphone visé le voit et le confirme.
#[test]
fn effacement_a_distance_vu_et_confirme_par_le_seul_destinataire() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let cpe = Some(m.jeton(Cpe));
        let a = m
            .appel(
                "POST",
                "/mobile/baux",
                cpe,
                Some(&bail("accueil.secours", 3)),
            )
            .await;
        assert_eq!(a.statut, StatusCode::CREATED, "{}", a.texte);
        let pool = base().await;
        let (cible,): (Uuid,) = sqlx::query_as("SELECT user_id FROM ent_mob_bail WHERE id = $1")
            .bind(Uuid::parse_str(a.json["id"].as_str().unwrap()).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
        let chemin = format!("/mobile/parc/personnes/{cible}/purge");
        let refus = m.appel("POST", &chemin, Some(m.jeton(Prof)), None).await;
        assert_eq!(refus.statut, StatusCode::FORBIDDEN, "{}", refus.texte);
        let ordre = m
            .appel("POST", &chemin, Some(m.jeton(Direction)), None)
            .await;
        assert_eq!(ordre.statut, StatusCode::OK, "{}", ordre.texte);
        assert!(ordre.json.as_u64().unwrap() >= 1);

        assert!(m
            .appel("GET", "/mobile/purges", Some(m.jeton(Prof)), None)
            .await
            .est_vide());
        let vus = m.appel("GET", "/mobile/purges", cpe, None).await;
        let id = vus.json[0]["id"].as_str().expect("ordre").to_string();
        let faux = m
            .appel(
                "POST",
                &format!("/mobile/purges/{id}/confirmation"),
                Some(m.jeton(Prof)),
                None,
            )
            .await;
        assert_eq!(faux.statut, StatusCode::NOT_FOUND);
        let ok = m
            .appel(
                "POST",
                &format!("/mobile/purges/{id}/confirmation"),
                cpe,
                None,
            )
            .await;
        assert_eq!(ok.statut, StatusCode::NO_CONTENT, "{}", ok.texte);
        assert!(m.appel("GET", "/mobile/purges", cpe, None).await.est_vide());
        assert!(m.appel("GET", "/mobile/baux", cpe, None).await.est_vide());
    });
}

/// Un appareil déclaré perdu est révoqué, sa session fermée, et l'inventaire dit ce qu'il emportait.
#[test]
fn appareil_perdu_revoque_la_session_et_rend_l_inventaire() {
    let m = monde_ou_skip!();
    rt().block_on(async {
        let email = m.a.emails.get(&Administratif).expect("administratif");
        let l = m
            .appel(
                "POST",
                "/auth/login",
                None,
                Some(&json!({"email": email, "password": m.a.mot_de_passe, "etablissement_id": m.a.objets.etab})),
            )
            .await;
        let jeton = l.json["token"].as_str().expect("jeton").to_string();
        let bail_cree = m.appel("POST", "/mobile/baux", Some(&jeton), Some(&bail("appel.jour", 25))).await;
        assert_eq!(bail_cree.statut, StatusCode::CREATED, "{}", bail_cree.texte);
        let pool = base().await;
        let (user, session, etab): (Uuid, Uuid, Uuid) =
            sqlx::query_as("SELECT user_id, session_id, etablissement_id FROM ent_mob_bail WHERE id = $1")
                .bind(Uuid::parse_str(bail_cree.json["id"].as_str().unwrap()).unwrap())
                .fetch_one(&pool)
                .await
                .unwrap();
        // L'enrôlement signé est couvert par les tests de MB4 ; ici l'appareil est posé directement.
        let appareil = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_mob_appareil (id, etablissement_id, user_id, session_id, nom, plateforme, cle_publique)
             VALUES ($1, $2, $3, $4, 'Téléphone de test', 'ios', $5)",
        )
        .bind(appareil)
        .bind(etab)
        .bind(user)
        .bind(session)
        .bind(format!("{:A<87}", appareil.simple().to_string()))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE ent_mob_bail SET appareil_id = $1 WHERE session_id = $2")
            .bind(appareil)
            .bind(session)
            .execute(&pool)
            .await
            .unwrap();

        let parc = m.appel("GET", "/mobile/parc", Some(m.jeton(Direction)), None).await;
        assert!(parc.texte.contains("Téléphone de test"), "{}", parc.texte);
        let chemin = format!("/mobile/parc/appareils/{appareil}/perdu");
        let inv = m.appel("POST", &chemin, Some(m.jeton(Direction)), None).await;
        assert_eq!(inv.statut, StatusCode::OK, "{}", inv.texte);
        assert_eq!(inv.json["nb_personnes"], 25);
        assert_eq!(inv.json["sensibilite_max"], "C2");
        let apres = m.appel("GET", "/auth/me", Some(&jeton), None).await;
        assert_eq!(apres.statut, StatusCode::UNAUTHORIZED, "session de l'appareil perdu fermée");
        let encore = m.appel("POST", &chemin, Some(m.jeton(Direction)), None).await;
        assert_eq!(encore.statut, StatusCode::NOT_FOUND);
    });
}
