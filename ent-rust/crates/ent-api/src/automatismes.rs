//! Socle 31 (lot AU2) : routes `/automatismes` : la page « Ce que ScolIA fait automatiquement ici » et le réglage des
//! automatismes réglables. Droits `automatismes.lire` et `automatismes.regler` (administration, direction). Le serveur
//! refuse de désactiver un automatisme obligatoire et toute valeur hors bornes.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::automatismes::*;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/automatismes", get(lister))
        .route("/automatismes/{code}/reglage", post(regler))
}

async fn lister(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<AutomatismeDto>>> {
    s.ent
        .automatismes_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<ReglerAutomatismeBody>,
) -> Res<StatusCode> {
    s.ent
        .regler_automatisme_for_actor(se.etablissement_id, se.user_id, &se.role, &code, &b)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
