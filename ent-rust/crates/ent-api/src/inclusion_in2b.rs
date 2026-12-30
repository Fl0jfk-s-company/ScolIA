//! Routes du lot IN2b du socle 35 (inclusion) : versions figées, signatures, mise en vigueur, reconduction
//! (`35_INCLUSION.md` §13.3, INC-120 à INC-128).
//!
//! L'autorité est `ent-db` (`inclusion_in2b.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_in2b::{CreerVersion, SignerVersion, VersionVue};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/dossiers/{id}/versions", post(creer))
        .route("/inclusion/dossiers/{id}/reconduction", post(reconduire))
        .route("/inclusion/versions/{id}", get(lire))
        .route("/inclusion/versions/{id}/soumission", post(soumettre))
        .route("/inclusion/versions/{id}/abandon", post(abandonner))
        .route("/inclusion/versions/{id}/signature", post(signer))
        .route("/inclusion/a-signer", get(a_signer))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<CreerVersion>,
) -> Res<(StatusCode, Json<VersionVue>)> {
    st.ent
        .inclusion_version_creer_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn reconduire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<VersionVue>)> {
    st.ent
        .inclusion_version_reconduire_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<VersionVue>> {
    json(
        st.ent
            .inclusion_version_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn soumettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<VersionVue>> {
    json(
        st.ent
            .inclusion_version_soumettre_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn abandonner(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<VersionVue>> {
    json(
        st.ent
            .inclusion_version_abandonner_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerVersion>,
) -> Res<Json<VersionVue>> {
    json(
        st.ent
            .inclusion_version_signer_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
            .await,
    )
}

async fn a_signer(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<VersionVue>>> {
    json(
        st.ent
            .inclusion_a_signer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}
