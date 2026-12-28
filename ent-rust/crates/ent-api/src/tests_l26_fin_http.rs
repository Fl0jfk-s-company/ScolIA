//! L26 (HTTP) : fin de contrat et vue de plusieurs établissements. Session, droits, confirmation, deux personnes.
//! Les règles sont essayées dans `ent-db` (`tests_l26_fin.rs`).

use super::tests_l3::{appel, url_locale};
use super::*;
use axum::http::StatusCode;
use ent_auth::{Action, Portee};
use ent_db::{Droit, RoleSaisie, LABO_PASSWORD};
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn l26_http_fin_de_contrat() {
    let Some(url) = url_locale() else {
        eprintln!("skip L26 HTTP: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let etab = cast.etablissement_id;
    let app = app(state.clone());
    let (dir, prof, parent) = (
        cast.direction.token.as_str(),
        cast.prof.token.as_str(),
        cast.parent_lea.token.as_str(),
    );
    let j = state
        .ent
        .aujourdhui_etablissement(etab)
        .await
        .unwrap()
        .to_string();
    let annonce = json!({"contrat_termine_le": j, "suppression_prevue_le": j});

    let gestes = [
        ("GET", "/rgpd/fin-contrat", None),
        ("POST", "/rgpd/fin-contrat", Some(annonce.clone())),
        (
            "POST",
            "/rgpd/fin-contrat/export",
            Some(json!({"reference": "manifeste-l26"})),
        ),
        (
            "POST",
            "/rgpd/fin-contrat/archives",
            Some(json!({"remises_a": "Archives départementales", "le": j})),
        ),
        (
            "POST",
            "/rgpd/fin-contrat/annulation",
            Some(json!({"motif": "essai de droits"})),
        ),
    ];
    for (m, uri, corps) in &gestes {
        let (st, _) = appel(&app, m, uri, None, corps.clone()).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "sans session : {m} {uri}");
        for jeton in [prof, parent] {
            let (st, v) = appel(&app, m, uri, Some(jeton), corps.clone()).await;
            assert_eq!(st, StatusCode::FORBIDDEN, "{m} {uri} : {v}");
        }
    }

    let (st, v) = appel(&app, "GET", "/rgpd/mes-etablissements", Some(prof), None).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v.as_array().map(Vec::len), Some(0));
    let (st, v) = appel(&app, "GET", "/rgpd/mes-etablissements", Some(dir), None).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v[0]["courant"], true);

    let (st, v) = appel(&app, "POST", "/rgpd/fin-contrat", Some(dir), Some(annonce)).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["en_cours"]["etat"], "annoncee");
    let (st, v) = appel(
        &app,
        "POST",
        "/rgpd/fin-contrat/export",
        Some(dir),
        Some(json!({"reference": "manifeste-l26"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");

    let mut approbateurs = Vec::new();
    for compte in [&cast.comptas[0], &cast.comptas[1]] {
        let droit = |action| Droit {
            action,
            portee: Portee::Etablissement,
            cibles: vec![],
        };
        let role = state
            .ent
            .creer_role_for_actor(
                etab,
                cast.admin.user_id,
                "admin",
                RoleSaisie {
                    nom: format!("Approbateur {}", &Uuid::new_v4().simple().to_string()[..6]),
                    description: None,
                    modele: None,
                    droits: vec![droit(Action::ConservationFinContratApprouver)],
                },
            )
            .await
            .expect("rôle");
        state
            .ent
            .attribuer_role_for_actor(
                etab,
                cast.admin.user_id,
                "admin",
                role.id,
                compte.user_id,
                None,
            )
            .await
            .expect("attribution");
        approbateurs.push(compte.token.as_str());
    }
    let uri = "/rgpd/fin-contrat/approbation";
    let bonne = json!({"confirmation": LABO_PASSWORD});
    let (st, _) = appel(
        &app,
        "POST",
        uri,
        Some(approbateurs[0]),
        Some(json!({"confirmation": "faux mot de passe"})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(&app, "POST", uri, Some(dir), Some(bonne.clone())).await;
    assert_eq!(
        st,
        StatusCode::FORBIDDEN,
        "la direction n'a pas le droit d'approuver"
    );
    let (st, v) = appel(
        &app,
        "POST",
        uri,
        Some(approbateurs[0]),
        Some(bonne.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(
        (
            v["en_cours"]["approbations"].as_i64(),
            v["en_cours"]["approuve_par_moi"].as_bool()
        ),
        (Some(1), Some(true))
    );
    let (st, _) = appel(
        &app,
        "POST",
        uri,
        Some(approbateurs[0]),
        Some(bonne.clone()),
    )
    .await;
    assert_eq!(
        st,
        StatusCode::CONFLICT,
        "la même personne ne compte qu'une fois"
    );
    let (st, v) = appel(&app, "POST", uri, Some(approbateurs[1]), Some(bonne)).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["en_cours"]["etat"], "suppression_approuvee");
}
