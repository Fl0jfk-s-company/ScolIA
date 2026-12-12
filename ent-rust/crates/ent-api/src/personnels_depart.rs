//! Routes du départ guidé d'un agent (socle 6, lot P7). Préfixes `/personnels/agents/{id}/departs` et
//! `/personnels/departs`. L'autorité est `ent-db` (`personnels_depart.rs`) : droit `personnels.gerer`, contrôles de
//! chaque étape, cloisonnement par établissement, journal. Types : `ent_types::personnels_depart`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::personnels_depart::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/personnels/agents/{id}/departs",
            get(lister).post(planifier),
        )
        .route("/personnels/departs/{id}", get(lire))
        .route("/personnels/departs/{id}/execution", post(executer))
        .route("/personnels/departs/{id}/annulation", post(annuler))
}

async fn lister(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DepartDto>>> {
    state
        .ent
        .departs_agent_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn planifier(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PlanifierDepartBody>,
) -> Res<(StatusCode, Json<DepartDto>)> {
    state
        .ent
        .planifier_depart_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b,
        )
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn lire(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DepartDto>> {
    state
        .ent
        .depart_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn executer(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DepartDto>> {
    state
        .ent
        .executer_depart_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DepartDto>> {
    state
        .ent
        .annuler_depart_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}
