//! Listes nommées des écrans RH (socle 49, RH23 à RH26). L'autorité est `ent-db` ; aucune réponse en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use ent_types::paie_rh_listes::{EleveNommeDto, EngagementNommeDto};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/engagements-nommes", get(h_rh_engagements_nommes_a))
        .route("/rh/suivis-publics/{id}/aesh/noms", get(h_rh_aesh_noms_a))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /rh/engagements-nommes`
async fn h_rh_engagements_nommes_a(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<EngagementNommeDto>>> {
    st.ent
        .rh_engagements_nommes_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/suivis-publics/{id}/aesh/noms`
async fn h_rh_aesh_noms_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EleveNommeDto>>> {
    st.ent
        .rh_aesh_noms_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}
