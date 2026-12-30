//! Routes HTTP de rapports collectifs sous secret statistique (RH9) (socle 49, paie).
//!
//! L'autorité est `ent-db` : **aucun contrôle de rôle codé en dur ici**. Aucune réponse n'est mise en cache.

#![allow(clippy::too_many_arguments)]

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::paie_rh::*;
use serde::Deserialize;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/rapports/effectifs", get(h_rh_rapport_effectifs_a))
        .route("/rh/rapports/masse-salariale", get(h_rh_masse_salariale_a))
        .route("/rh/rapports/comparaison-remunerations", get(h_rh_comparer_remunerations_a))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

#[derive(Debug, Deserialize)]
struct QRhRapportEffectifsA {
    au: Option<NaiveDate>,
    depuis: NaiveDate,
}

/// `GET /rh/rapports/effectifs`
async fn h_rh_rapport_effectifs_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhRapportEffectifsA>,
) -> Res<Json<RapportEffectifsDto>> {
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_rapport_effectifs_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
            q.depuis,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhMasseSalarialeA {
    mois: NaiveDate,
}

/// `GET /rh/rapports/masse-salariale`
async fn h_rh_masse_salariale_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhMasseSalarialeA>,
) -> Res<Json<MasseSalarialeDto>> {
    st.ent
        .rh_masse_salariale_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.mois,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhComparerRemunerationsA {
    au: Option<NaiveDate>,
}

/// `GET /rh/rapports/comparaison-remunerations`
async fn h_rh_comparer_remunerations_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhComparerRemunerationsA>,
) -> Res<Json<Vec<ComparaisonRemunerationDto>>> {
    let maintenant = Utc::now();
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_comparer_remunerations_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
