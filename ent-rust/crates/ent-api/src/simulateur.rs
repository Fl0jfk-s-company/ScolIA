//! Simulateur d'effectifs et de moyens : routes JSON et export CSV, les droits sont tenus par `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::map_response;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::simulateur::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/pilotage/simulateur/depart", get(depart))
        .route("/pilotage/simulateur/comparer", get(comparer))
        .route("/pilotage/simulateur/scenarios", get(lister).post(creer))
        .route(
            "/pilotage/simulateur/scenarios/{id}",
            get(lire).put(modifier),
        )
        .route(
            "/pilotage/simulateur/scenarios/{id}/dupliquer",
            post(dupliquer),
        )
        .route(
            "/pilotage/simulateur/scenarios/{id}/archiver",
            post(archiver),
        )
        .route(
            "/pilotage/simulateur/scenarios/{id}/export.csv",
            get(exporter),
        )
        .layer(map_response(sans_cache))
}

async fn sans_cache(mut r: Response) -> Response {
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

#[derive(Deserialize)]
struct Annee {
    annee: Option<Uuid>,
}

async fn depart(
    State(s): State<AppState>,
    se: EntSession,
    Query(a): Query<Annee>,
) -> Res<SimDepartDto> {
    s.ent
        .simulateur_depart_for_actor(se.etablissement_id, se.user_id, &se.role, a.annee)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct Ids {
    ids: String,
}

async fn comparer(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Ids>,
) -> Res<Vec<SimScenarioDto>> {
    let ids = q
        .ids
        .split(',')
        .map(|i| Uuid::parse_str(i.trim()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "scénarios illisibles".to_string(),
            )
        })?;
    s.ent
        .simulateur_comparer_for_actor(se.etablissement_id, se.user_id, &se.role, &ids)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lister(State(s): State<AppState>, se: EntSession) -> Res<Vec<SimScenarioResume>> {
    s.ent
        .simulateur_scenarios_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerScenarioBody>,
) -> Res<SimScenarioDto> {
    s.ent
        .simulateur_creer_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<SimScenarioDto> {
    s.ent
        .simulateur_scenario_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierScenarioBody>,
) -> Res<SimScenarioDto> {
    s.ent
        .simulateur_modifier_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dupliquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<SimScenarioDto> {
    s.ent
        .simulateur_dupliquer_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn archiver(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Vec<SimScenarioResume>> {
    s.ent
        .simulateur_archiver_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn exporter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Result<Response, (StatusCode, String)> {
    let csv = s
        .ent
        .simulateur_csv_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"simulation-effectifs.csv\"",
            ),
        ],
        csv,
    )
        .into_response())
}
