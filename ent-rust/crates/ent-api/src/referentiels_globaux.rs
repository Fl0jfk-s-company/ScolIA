//! Référentiels globaux (socle 9, lots X4 et X4 bis) : communes, pays et adresses, lus par tout compte
//! connecté (données publiques, aucune donnée d'établissement). Chargement par l'opérateur :
//! `ent-api referentiels …` (aucune route d'écriture).

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use ent_db::referentiels_globaux::{Adresse, Commune, Pays, VersionReferentiel};
use serde::Deserialize;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/referentiels/communes", get(communes))
        .route("/referentiels/pays", get(pays))
        .route("/referentiels/adresses", get(adresses))
        .route("/referentiels/versions", get(versions))
}

#[derive(Debug, Deserialize)]
struct Recherche {
    #[serde(default)]
    q: String,
    code_postal: Option<String>,
}

async fn communes(
    State(s): State<AppState>,
    _session: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<Commune>>> {
    Ok(Json(
        s.ent.referentiel_communes(&r.q).await.map_err(map_db)?,
    ))
}

async fn pays(
    State(s): State<AppState>,
    _session: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<Pays>>> {
    Ok(Json(s.ent.referentiel_pays(&r.q).await.map_err(map_db)?))
}

async fn adresses(
    State(s): State<AppState>,
    _session: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<Adresse>>> {
    Ok(Json(
        s.ent
            .referentiel_adresses(&r.q, r.code_postal.as_deref())
            .await
            .map_err(map_db)?,
    ))
}

async fn versions(
    State(s): State<AppState>,
    _session: EntSession,
) -> Res<Json<Vec<VersionReferentiel>>> {
    Ok(Json(s.ent.referentiel_versions().await.map_err(map_db)?))
}
