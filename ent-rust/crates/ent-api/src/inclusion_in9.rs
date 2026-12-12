//! Routes du lot IN9 du socle 35 (inclusion) : transitions, dossier de liaison (INC-250 à 253, 280).
//!
//! L'autorité est `ent-db` (`inclusion_in9.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_in9::{
    LiaisonVue, ProposerLiaison, RecevoirLiaison, ReponseLiaison, TransmettreLiaison,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/liaisons", get(liaisons).post(proposer))
        .route("/inclusion/liaisons/arrivee", post(recevoir))
        .route("/inclusion/liaisons/{id}/reponse", post(repondre))
        .route("/inclusion/liaisons/{id}/transmission", post(transmettre))
        .route("/inclusion/liaisons/{id}/relecture", post(relire))
        .route("/inclusion/liaisons/{id}/abandon", post(abandonner))
        .route("/inclusion/mes-liaisons", get(mes_liaisons))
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

#[derive(Debug, Deserialize)]
struct FiltreEleve {
    eleve: Uuid,
}

async fn liaisons(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<LiaisonVue>>> {
    json(
        st.ent
            .inclusion_liaisons_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn proposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<ProposerLiaison>,
) -> Res<(StatusCode, Json<LiaisonVue>)> {
    st.ent
        .inclusion_liaison_proposer_for_actor(s.etablissement_id, s.user_id, &s.role, p)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn recevoir(
    State(st): State<AppState>,
    s: EntSession,
    Json(r): Json<RecevoirLiaison>,
) -> Res<(StatusCode, Json<LiaisonVue>)> {
    st.ent
        .inclusion_liaison_recevoir_for_actor(s.etablissement_id, s.user_id, &s.role, r)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseLiaison>,
) -> Res<Json<LiaisonVue>> {
    json(
        st.ent
            .inclusion_liaison_repondre_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
            .await,
    )
}

async fn transmettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TransmettreLiaison>,
) -> Res<Json<LiaisonVue>> {
    json(
        st.ent
            .inclusion_liaison_transmettre_for_actor(s.etablissement_id, s.user_id, &s.role, id, t)
            .await,
    )
}

async fn relire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LiaisonVue>> {
    json(
        st.ent
            .inclusion_liaison_relire_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn abandonner(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_liaison_abandonner_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes_liaisons(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<LiaisonVue>>> {
    json(
        st.ent
            .inclusion_mes_liaisons_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
            .await,
    )
}
