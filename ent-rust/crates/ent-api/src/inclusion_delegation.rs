//! Socle 35, IN9 : routes de la personne de confiance (INC-304).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_delegation::{DelegationsEleve, Deleguer, EleveDelegue, ModifierDelegation, ReglageDelegation};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/delegations", get(lister).post(deleguer))
        .route("/inclusion/delegations/{id}/revoquer", post(revoquer))
        .route("/inclusion/delegations/{id}/modifier", post(modifier))
        .route("/inclusion/delegations/recues", get(recues))
        .route("/inclusion/delegations/reglage", get(reglage).post(regler))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct FiltreEleve {
    eleve: Uuid,
}

async fn lister(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltreEleve>) -> Res<Json<DelegationsEleve>> {
    json(st.ent.inclusion_delegations_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve).await)
}

async fn deleguer(State(st): State<AppState>, s: EntSession, Json(d): Json<Deleguer>) -> Res<(StatusCode, Json<Cree>)> {
    st.ent.inclusion_deleguer_for_actor(s.etablissement_id, s.user_id, &s.role, d).await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn revoquer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.inclusion_delegation_revoquer_for_actor(s.etablissement_id, s.user_id, &s.role, id).await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn modifier(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(m): Json<ModifierDelegation>) -> Res<StatusCode> {
    st.ent.inclusion_delegation_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, m).await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn recues(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EleveDelegue>>> {
    json(st.ent.inclusion_delegations_recues_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn reglage(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglageDelegation>> {
    json(st.ent.inclusion_delegation_reglage_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn regler(State(st): State<AppState>, s: EntSession, Json(r): Json<ReglageDelegation>) -> Res<Json<ReglageDelegation>> {
    json(st.ent.inclusion_delegation_regler_for_actor(s.etablissement_id, s.user_id, &s.role, r).await)
}
