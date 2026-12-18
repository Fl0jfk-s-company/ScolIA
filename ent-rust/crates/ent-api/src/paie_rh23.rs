//! Routes HTTP de régime juridique d'un engagement (RH23) (socle 49, paie).
//!
//! L'autorité est `ent-db` : **aucun contrôle de rôle codé en dur ici**. Aucune réponse n'est mise en cache.

#![allow(clippy::too_many_arguments)]

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::paie_rh::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/engagements/{id}/regimes", post(h_rh_proposer_regime_a).get(h_rh_regimes_engagement_a))
        .route("/rh/regimes/{id}/confirmation", post(h_rh_confirmer_regime_a))
        .route("/rh/regimes/{id}/changement", post(h_rh_changer_regime_a))
        .route("/rh/regimes/a-revoir", get(h_rh_regimes_a_revoir_a))
        .route("/rh/regimes/effectifs", get(h_rh_effectifs_par_regime_a))
        .route("/rh/moi/engagements", get(h_rh_mes_engagements_a))
        .route("/rh/agents/{id}/engagements", get(h_rh_engagements_agent_a))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

/// `POST /rh/engagements/{id}/regimes`
async fn h_rh_proposer_regime_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ProposerRegimeBody>,
) -> Res<(StatusCode, Json<RegimeEngagementDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_proposer_regime_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `GET /rh/engagements/{id}/regimes`
async fn h_rh_regimes_engagement_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RegimeEngagementDto>>> {
    st.ent
        .rh_regimes_engagement_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/regimes/{id}/confirmation`
async fn h_rh_confirmer_regime_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RegimeEngagementDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_confirmer_regime_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/regimes/{id}/changement`
async fn h_rh_changer_regime_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ChangerRegimeBody>,
) -> Res<(StatusCode, Json<RegimeEngagementDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_changer_regime_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhRegimesARevoirA {
    au: Option<NaiveDate>,
}

/// `GET /rh/regimes/a-revoir`
async fn h_rh_regimes_a_revoir_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhRegimesARevoirA>,
) -> Res<Json<Vec<EngagementARevoirDto>>> {
    let aujourdhui = Utc::now().date_naive();
    st.ent
        .rh_regimes_a_revoir_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhEffectifsParRegimeA {
    au: Option<NaiveDate>,
}

/// `GET /rh/regimes/effectifs`
async fn h_rh_effectifs_par_regime_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhEffectifsParRegimeA>,
) -> Res<Json<Vec<EffectifRegimeDto>>> {
    let aujourdhui = Utc::now().date_naive();
    st.ent
        .rh_effectifs_par_regime_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhMesEngagementsA {
    au: Option<NaiveDate>,
}

/// `GET /rh/moi/engagements`
async fn h_rh_mes_engagements_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhMesEngagementsA>,
) -> Res<Json<Vec<MonEngagementDto>>> {
    let aujourdhui = Utc::now().date_naive();
    st.ent
        .rh_mes_engagements_a(
            s.etablissement_id,
            s.user_id,
            q.au.unwrap_or(aujourdhui),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/agents/{id}/engagements` : les engagements d'un agent, pour les choisir dans un formulaire.
async fn h_rh_engagements_agent_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<QRhMesEngagementsA>,
) -> Res<Json<Vec<EngagementAgentDto>>> {
    let aujourdhui = Utc::now().date_naive();
    st.ent
        .rh_engagements_agent_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            q.au.unwrap_or(aujourdhui),
        )
        .await
        .map(Json)
        .map_err(map_db)
}
