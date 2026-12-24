//! Invitation en une fois des comptes en attente : aperçu sans effet, puis envoi des lignes demandées.

use axum::extract::State;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::comptes_invitations::EnvoiInvitationsDto;

use crate::auth::EntSession;
use crate::routes::{base_url_publique, map_db};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/comptes/invitations/attente", get(apercu))
        .route("/comptes/invitations/envoyer", post(envoyer))
}

/// Noms et adresses : jamais gardés en cache.
fn sans_cache<T: serde::Serialize>(v: T) -> Response {
    let mut r = Json(v).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn apercu(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    se.require_manage_eleves()?;
    let a = s
        .ent
        .invitations_apercu_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(a))
}

async fn envoyer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EnvoiInvitationsDto>,
) -> Res<Response> {
    se.require_manage_eleves()?;
    let r = s
        .ent
        .invitations_envoyer_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b,
            &base_url_publique(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}
