//! Habilitations à renouveler et liste de contrôle d'arrivée : routes JSON, les droits sont tenus par `ent-db`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_types::personnels_suivi::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/personnels/habilitations", get(habilitations))
        .route("/personnels/arrivees", get(arrivees))
        .route("/personnels/arrivees/points", post(ajouter_point))
        .route("/personnels/arrivees/points/{id}", delete(retirer_point))
        .route("/personnels/arrivees/{agent}", post(cocher))
}

async fn habilitations(State(s): State<AppState>, se: EntSession) -> Res<Vec<HabilitationDto>> {
    s.ent
        .qualifications_suivies_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn arrivees(State(s): State<AppState>, se: EntSession) -> Res<ArriveesDto> {
    s.ent
        .arrivees_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ajouter_point(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PointArriveeBody>,
) -> Res<ArriveesDto> {
    s.ent
        .ajouter_point_arrivee_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_point(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ArriveesDto> {
    s.ent
        .retirer_point_arrivee_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn cocher(
    State(s): State<AppState>,
    se: EntSession,
    Path(agent): Path<Uuid>,
    Json(b): Json<CocherArriveeBody>,
) -> Res<ArriveesDto> {
    s.ent
        .cocher_arrivee_for_actor(se.etablissement_id, se.user_id, &se.role, agent, &b)
        .await
        .map(Json)
        .map_err(map_db)
}
