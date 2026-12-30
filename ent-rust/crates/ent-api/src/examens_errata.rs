//! Routes d'EXA-422 (socle 38) : errata reçus en salle.
//!
//! L'autorité est `ent-db` (`examens_errata.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_errata::ErratumVue;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/examens/epreuves/{id}/errata", get(liste).post(publier))
        .route("/examens/mes-errata", get(mes_errata))
        .route("/examens/errata/{id}/lu", post(lu))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

#[derive(Debug, Deserialize)]
struct NouvelErratum {
    texte: String,
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ErratumVue>>> {
    st.ent
        .examens_errata_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn publier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelErratum>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_erratum_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id, &n.texte)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn mes_errata(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ErratumVue>>> {
    st.ent
        .examens_mes_errata_for_actor(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lu(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent
        .examens_erratum_lu_for_actor(s.etablissement_id, s.user_id, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
