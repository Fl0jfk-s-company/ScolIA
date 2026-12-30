//! Route du renouvellement d'un engagement (socle 6, lot P16a). L'autorité est `ent-db`
//! (`personnels_renouvellement.rs`) : droit `personnels.gerer`, cloisonnement, journal.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use ent_types::personnels_renouvellement::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/personnels/engagements/{id}/renouvellement",
        post(renouveler),
    )
}

async fn renouveler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RenouvelerEngagementBody>,
) -> Result<Json<RenouvellementDto>, (StatusCode, String)> {
    s.ent
        .renouveler_engagement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}
