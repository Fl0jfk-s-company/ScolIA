//! Routes HTTP de DSN de la paie (RH17b/RH17c, RHP-292, RHP-293) (socle 49, paie).
//!
//! L'autorité est `ent-db` : **aucun contrôle de rôle codé en dur ici**. Aucune réponse n'est mise en cache.

#![allow(clippy::too_many_arguments)]

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/dsn", get(h_dsn_lister_a).post(h_dsn_enregistrer_a))
        .route("/paie/dsn/{id}/depot", post(h_dsn_deposer_a))
        .route("/paie/dsn/{id}/retours", post(h_dsn_retour_a))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

/// `GET /paie/dsn`
async fn h_dsn_lister_a(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DsnDto>>> {
    st.ent
        .dsn_lister_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/dsn`
async fn h_dsn_enregistrer_a(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EnregistrerDsnBody>,
) -> Res<(StatusCode, Json<DsnDto>)> {
    let maintenant = Utc::now();
    st.ent
        .dsn_enregistrer_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `POST /paie/dsn/{id}/depot`
async fn h_dsn_deposer_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerDsnBody>,
) -> Res<Json<DsnDto>> {
    st.ent
        .dsn_deposer_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/dsn/{id}/retours`
async fn h_dsn_retour_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetourDsnBody>,
) -> Res<Json<RetourDsnDto>> {
    let maintenant = Utc::now();
    st.ent
        .dsn_retour_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
