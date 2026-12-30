//! Routes du lot IN5b du socle 35 (inclusion) : bilans des professeurs avant la réunion (INC-202, INC-203).
//!
//! L'autorité est `ent-db` (`inclusion_in5b.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_in5b::{
    BilanARediger, BilanDemande, BilansReunion, DemanderBilans, NouveauBilan,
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
        .route("/inclusion/reunions/{id}/bilans", get(bilans).post(saisir))
        .route("/inclusion/reunions/{id}/bilans/demande", post(demander))
        .route("/inclusion/mes-bilans-a-rediger", get(mes_bilans))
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
struct BilanCree {
    id: Uuid,
}

async fn demander(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DemanderBilans>,
) -> Res<(StatusCode, Json<BilanDemande>)> {
    st.ent
        .inclusion_reunion_bilans_demander_for_actor(s.etablissement_id, s.user_id, &s.role, id, d)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn saisir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauBilan>,
) -> Res<(StatusCode, Json<BilanCree>)> {
    st.ent
        .inclusion_reunion_bilan_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(BilanCree { id })))
        .map_err(map_db)
}

async fn bilans(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BilansReunion>> {
    json(
        st.ent
            .inclusion_reunion_bilans_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn mes_bilans(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<BilanARediger>>> {
    json(
        st.ent
            .inclusion_mes_bilans_a_rediger_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}
