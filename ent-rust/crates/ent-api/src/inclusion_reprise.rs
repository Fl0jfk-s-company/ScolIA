//! Routes de la reprise de l'ancien suivi d'accompagnement (socle 34 S12, socle 35) et des personnes proposables aux
//! écrans des réunions et des accompagnants. L'autorité est `ent-db` (`inclusion_reprise.rs`). Rien n'est mis en cache.

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use ent_db::inclusion_reprise::{ApercuReprise, AppliquerReprise, Candidats, RepriseFaite};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/reprise", get(apercu).post(appliquer))
        .route("/inclusion/candidats", get(candidats))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

async fn apercu(State(st): State<AppState>, s: EntSession) -> Res<ApercuReprise> {
    st.ent
        .inclusion_reprise_apercu_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn appliquer(
    State(st): State<AppState>,
    s: EntSession,
    Json(a): Json<AppliquerReprise>,
) -> Res<RepriseFaite> {
    st.ent
        .inclusion_reprise_appliquer_for_actor(s.etablissement_id, s.user_id, &s.role, a)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct FiltreEleve {
    eleve: Option<Uuid>,
}

async fn candidats(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Candidats> {
    st.ent
        .inclusion_candidats_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
        .await
        .map(Json)
        .map_err(map_db)
}
