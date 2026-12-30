//! Routes du lot EX9 du socle 38 (examens) : fraude présumée, procès-verbal, suites décidées par la direction (EXA-230 à 233).
//!
//! L'autorité est `ent-db` (`examens_ex9.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.
//! Aucune route n'existe pour les élèves ni les familles, et aucune route ne propose de sanction (R-EX24).

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex9::{
    DecisionFraude, FraudeDetail, FraudeVue, NouvelleFraude, RapportFraude, SignaturePv,
};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/examens/fraudes", post(declarer))
        .route("/examens/epreuves/{id}/fraudes", get(liste))
        .route("/examens/fraudes/{id}", get(detail))
        .route("/examens/fraudes/{id}/rapport", post(rapporter))
        .route("/examens/fraudes/{id}/signature", post(signer))
        .route("/examens/fraudes/{id}/transmission", post(transmission))
        .route("/examens/fraudes/{id}/decision", post(decider))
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

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

async fn declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleFraude>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_fraude_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<FraudeVue>>> {
    json(
        st.ent
            .examens_fraudes_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn detail(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FraudeDetail>> {
    json(
        st.ent
            .examens_fraude_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn rapporter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<RapportFraude>,
) -> Res<StatusCode> {
    st.ent
        .examens_fraude_rapporter_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<SignaturePv>,
) -> Res<StatusCode> {
    st.ent
        .examens_fraude_signer_for_actor(s.etablissement_id, s.user_id, &s.role, id, g)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn transmission(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_fraude_transmission_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DecisionFraude>,
) -> Res<StatusCode> {
    st.ent
        .examens_fraude_decider_for_actor(s.etablissement_id, s.user_id, &s.role, id, d)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
