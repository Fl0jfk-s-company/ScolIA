//! Annuaire « Qui appeler ? » : routes JSON, les droits sont tenus par `ent-db`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::annuaire_tel::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res = Result<Json<Vec<NumeroDto>>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/personnels/telephones", get(lister).post(creer))
        .route(
            "/personnels/telephones/{id}",
            put(modifier).delete(supprimer),
        )
        .route("/personnels/telephones/import", post(importer))
}

async fn lister(State(s): State<AppState>, session: EntSession) -> Res {
    s.ent
        .numeros_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<EnregistrerNumeroBody>,
) -> Res {
    s.ent
        .enregistrer_numero_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            None,
            &b,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EnregistrerNumeroBody>,
) -> Res {
    s.ent
        .enregistrer_numero_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            Some(id),
            &b,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn supprimer(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res {
    s.ent
        .supprimer_numero_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn importer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ImportNumerosBody>,
) -> Result<Json<ImportNumerosResultat>, (StatusCode, String)> {
    s.ent
        .importer_numeros_for_actor(session.etablissement_id, session.user_id, &session.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}
