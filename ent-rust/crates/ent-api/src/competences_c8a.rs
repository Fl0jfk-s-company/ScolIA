//! Socle 22, lot C8a : `GET /competences/pre-controle`. L'autorité est `ent-db`.

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::competences_c8a::PreControle;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/competences/pre-controle", get(pre_controle))
        .route("/competences/pre-controle/relance", post(relancer))
        .route("/competences/pre-controle/export", get(exporter))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

#[derive(Deserialize)]
struct Filtre {
    classe_id: Uuid,
    periode_id: Uuid,
}

async fn pre_controle(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<PreControle>> {
    st.ent
        .competences_pre_controle_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            f.classe_id,
            f.periode_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relancer(
    State(st): State<AppState>,
    s: EntSession,
    Json(f): Json<Filtre>,
) -> Res<Json<serde_json::Value>> {
    st.ent
        .competences_relancer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            f.classe_id,
            f.periode_id,
        )
        .await
        .map(|n| Json(serde_json::json!({ "personnes": n })))
        .map_err(map_db)
}

async fn exporter(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<axum::response::Response> {
    let csv = st
        .ent
        .competences_aide_lsu_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            f.classe_id,
            f.periode_id,
        )
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(
        csv.into_bytes(),
        "aide-saisie-lsu.csv",
        "text/csv; charset=utf-8",
    )
}
