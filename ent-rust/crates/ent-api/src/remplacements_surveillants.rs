//! Remplacements de surveillants : routes JSON, les droits sont tenus par `ent-db`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::remplacements_surveillants::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res = Result<Json<Vec<DemandeRemplacementDto>>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/personnels/remplacements-surveillants", get(lister).post(creer))
        .route("/personnels/remplacements-surveillants/{id}/reponses", post(repondre))
        .route("/personnels/remplacements-surveillants/{id}/choix", post(choisir))
        .route("/personnels/remplacements-surveillants/{id}/annulation", post(annuler))
}

async fn lister(State(s): State<AppState>, session: EntSession) -> Res {
    s.ent
        .remplacements_surveillants_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(State(s): State<AppState>, session: EntSession, Json(b): Json<NouvelleDemandeRemplacement>) -> Res {
    s.ent
        .creer_remplacement_surveillant_for_actor(session.etablissement_id, session.user_id, &session.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn repondre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponsesRemplacementBody>,
) -> Res {
    s.ent
        .repondre_remplacement_surveillant_for_actor(session.etablissement_id, session.user_id, &session.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn choisir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ChoisirRemplacantBody>,
) -> Res {
    s.ent
        .choisir_remplacant_for_actor(session.etablissement_id, session.user_id, &session.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res {
    s.ent
        .annuler_remplacement_surveillant_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}
