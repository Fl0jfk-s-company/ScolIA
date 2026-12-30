//! Routes HTTP de contrats publics de l'EPLE : AED, AESH, PEC (RH25) (socle 49, paie).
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
        .route("/rh/engagements/{id}/suivi-public", post(h_rh_declarer_suivi_public_a))
        .route("/rh/suivis-publics", get(h_rh_suivis_publics_a))
        .route("/rh/suivis-publics/proches", get(h_rh_caps_proches_a))
        .route("/rh/suivis-publics/{id}", post(h_rh_maj_suivi_public_a))
        .route("/rh/suivis-publics/{id}/aesh", post(h_rh_affecter_aesh_a).get(h_rh_aesh_eleves_a))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

/// `POST /rh/engagements/{id}/suivi-public`
async fn h_rh_declarer_suivi_public_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeclarerSuiviPublicBody>,
) -> Res<(StatusCode, Json<SuiviPublicDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_declarer_suivi_public_a(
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
struct QRhSuivisPublicsA {
    cadre: Option<String>,
}

/// `GET /rh/suivis-publics`
async fn h_rh_suivis_publics_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhSuivisPublicsA>,
) -> Res<Json<Vec<SuiviPublicDto>>> {
    st.ent
        .rh_suivis_publics_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.cadre.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhCapsProchesA {
    au: Option<NaiveDate>,
    horizon_jours: Option<i64>,
}

/// `GET /rh/suivis-publics/proches`
async fn h_rh_caps_proches_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhCapsProchesA>,
) -> Res<Json<Vec<SuiviPublicDto>>> {
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_caps_proches_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
            q.horizon_jours.unwrap_or(60),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/suivis-publics/{id}`
async fn h_rh_maj_suivi_public_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MajSuiviPublicBody>,
) -> Res<Json<SuiviPublicDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_maj_suivi_public_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/suivis-publics/{id}/aesh`
async fn h_rh_affecter_aesh_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AffecterAeshBody>,
) -> Res<(StatusCode, Json<AeshEleveDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_affecter_aesh_a(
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

/// `GET /rh/suivis-publics/{id}/aesh`
async fn h_rh_aesh_eleves_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AeshEleveDto>>> {
    st.ent
        .rh_aesh_eleves_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
