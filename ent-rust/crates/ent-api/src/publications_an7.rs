//! Socle 17, lot AN7 : traductions relues, version simple et courriers papier. Tout est jugé par `ent-db`.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::publications_an7::{SaisieTraduction, Traduction};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/publications/{id}/traductions", get(lister).post(saisir))
        .route(
            "/publications/{id}/traductions/{traduction}/relire",
            post(relire),
        )
        .route("/publications/{id}/courriers.pdf", get(courriers))
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Traduction>>> {
    s.ent
        .pub_traductions_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn saisir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SaisieTraduction>,
) -> Res<Json<Value>> {
    s.ent
        .pub_traduction_saisir_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(|tid| Json(json!({ "id": tid })))
        .map_err(map_db)
}

async fn relire(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, traduction)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .pub_traduction_relire_for_actor(se.etablissement_id, se.user_id, &se.role, id, traduction)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn courriers(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let lot = s
        .ent
        .pub_courriers_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    let mut r = axum::response::Response::new(axum::body::Body::from(lot.pdf));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"courriers.pdf\""),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    Ok(r)
}
