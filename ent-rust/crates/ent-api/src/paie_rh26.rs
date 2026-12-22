//! Routes HTTP de agents de la collectivité : habilitations, EPI, accidents de service (RH26) (socle 49, paie).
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
        .route("/rh/agents/{id}/habilitations", post(h_rh_declarer_habilitation_a))
        .route("/rh/habilitations", get(h_rh_habilitations_a))
        .route("/rh/agents/{id}/epi", post(h_rh_remettre_epi_agent_a))
        .route("/rh/epi-agents", get(h_rh_epi_agent_a))
        .route("/rh/agents/{id}/accidents-service", post(h_rh_declarer_accident_service_a))
        .route("/rh/accidents-service/{id}/transmission", post(h_rh_transmettre_accident_a))
        .route("/rh/accidents-service", get(h_rh_accidents_service_a))
        .route("/rh/collectivite/export", get(h_rh_export_collectivite_a))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

/// `POST /rh/agents/{id}/habilitations`
async fn h_rh_declarer_habilitation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeclarerHabilitationBody>,
) -> Res<(StatusCode, Json<HabilitationDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_declarer_habilitation_a(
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
struct QRhHabilitationsA {
    agent: Option<Uuid>,
    expirent_avant: Option<NaiveDate>,
    au: Option<NaiveDate>,
}

/// `GET /rh/habilitations`
async fn h_rh_habilitations_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhHabilitationsA>,
) -> Res<Json<Vec<HabilitationDto>>> {
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_habilitations_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.agent,
            q.expirent_avant,
            q.au.unwrap_or(aujourdhui),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/agents/{id}/epi`
async fn h_rh_remettre_epi_agent_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemettreEpiBody>,
) -> Res<(StatusCode, Json<EpiDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_remettre_epi_agent_a(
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
struct QRhEpiAgentA {
    agent: Option<Uuid>,
    seulement_a_renouveler: Option<bool>,
    au: Option<NaiveDate>,
}

/// `GET /rh/epi-agents`
async fn h_rh_epi_agent_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhEpiAgentA>,
) -> Res<Json<Vec<EpiDto>>> {
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_epi_agent_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.agent,
            q.seulement_a_renouveler.unwrap_or(false),
            q.au.unwrap_or(aujourdhui),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/agents/{id}/accidents-service`
async fn h_rh_declarer_accident_service_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeclarerAccidentServiceBody>,
) -> Res<(StatusCode, Json<AccidentServiceDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_declarer_accident_service_a(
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
struct QRhTransmettreAccidentA {
    le: Option<NaiveDate>,
}

/// `POST /rh/accidents-service/{id}/transmission`
async fn h_rh_transmettre_accident_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<QRhTransmettreAccidentA>,
) -> Res<StatusCode> {
    let maintenant = Utc::now();
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_transmettre_accident_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            q.le.unwrap_or(aujourdhui),
            maintenant,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhAccidentsServiceA {
    agent: Option<Uuid>,
    seulement_non_transmis: Option<bool>,
}

/// `GET /rh/accidents-service`
async fn h_rh_accidents_service_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhAccidentsServiceA>,
) -> Res<Json<Vec<AccidentServiceDto>>> {
    st.ent
        .rh_accidents_service_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.agent,
            q.seulement_non_transmis.unwrap_or(false),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhExportCollectiviteA {
    mois: NaiveDate,
}

/// `GET /rh/collectivite/export`
async fn h_rh_export_collectivite_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhExportCollectiviteA>,
) -> Res<Json<ExportCollectiviteDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_export_collectivite_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.mois,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
