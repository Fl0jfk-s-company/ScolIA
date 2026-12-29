//! Routes du lot SO12 du socle 36 : reprise des signalements de l'application actuelle.
//!
//! L'autorité est `ent-db` (`suivi_so12.rs`). Les chemins commencent par `/reprise` : rien n'y est écrit tant que
//! l'établissement n'est pas ouvert aux données réelles. Aucune réponse n'est mise en cache.

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::reprise_suivi::*;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/reprise/suivi-social/ouverture", post(ouvrir))
        .route("/reprise/suivi-social/decisions", post(decider))
        .route("/reprise/suivi-social/bilan", get(bilan))
        .route("/reprise/suivi-social/destructions", post(destruction))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

async fn ouvrir(
    State(state): State<AppState>,
    session: EntSession,
    Json(body): Json<OuvertureBody>,
) -> Res<Json<Vec<DecisionLue>>> {
    state
        .ent
        .reprise_suivi_ouvrir(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &body.origines,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decider(
    State(state): State<AppState>,
    session: EntSession,
    Json(body): Json<DecisionBody>,
) -> Res<Json<DecisionRendue>> {
    let personne_prevenue = state
        .ent
        .reprise_suivi_decider(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &body,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(DecisionRendue { personne_prevenue }))
}

async fn bilan(State(state): State<AppState>, session: EntSession) -> Res<Json<BilanReprise>> {
    state
        .ent
        .reprise_suivi_bilan(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn destruction(
    State(state): State<AppState>,
    session: EntSession,
    Json(body): Json<DestructionBody>,
) -> Res<StatusCode> {
    state
        .ent
        .reprise_suivi_destruction(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &body,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
