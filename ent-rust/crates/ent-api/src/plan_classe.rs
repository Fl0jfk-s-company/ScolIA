//! Plan de classe (N5) : `GET` / `PUT /cahier/plan-classe/cours/{cours}`. Le professeur du cours l'enregistre,
//! la direction le lit. L'établissement vient de la session.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use ent_types::plan_classe::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/cahier/plan-classe/cours/{cours}",
        get(lire).put(enregistrer),
    )
}

async fn lire(
    State(s): State<AppState>,
    session: EntSession,
    Path(cours): Path<Uuid>,
) -> Res<Json<PlanClasseDto>> {
    Ok(Json(
        s.ent
            .plan_classe_lire(&acteur(&session), cours)
            .await
            .map_err(map_db)?,
    ))
}

async fn enregistrer(
    State(s): State<AppState>,
    session: EntSession,
    Path(cours): Path<Uuid>,
    Json(b): Json<PlanClasseBody>,
) -> Res<Json<PlanClasseDto>> {
    Ok(Json(
        s.ent
            .plan_classe_enregistrer(&acteur(&session), cours, b)
            .await
            .map_err(map_db)?,
    ))
}
