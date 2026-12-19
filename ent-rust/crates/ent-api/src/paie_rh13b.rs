//! Routes de RH13b (socle 49) : indemnité de congés payés (maintien ou dixième) et provision de congés payés.
//!
//! L'autorité est `ent-db` (`paie_rh13b.rs`) : droits `paie.calculer` et `paie.bulletins.lire`, jamais pour sa propre paie (R-RH41),
//! taux et diviseur lus au référentiel validé. **Aucun contrôle de rôle codé en dur ici.** Données de paie : jamais en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh13b::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/rh/salaries/{id}/indemnite-conges",
            get(indemnites).post(calculer_indemnite),
        )
        .route(
            "/paie/employeurs/{id}/provision-conges",
            get(provisions).post(calculer_provision),
        )
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /rh/salaries/{id}/indemnite-conges` (`paie.bulletins.lire`).
async fn indemnites(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<IndemniteCongesDto>>> {
    st.ent
        .paie_indemnites_conges_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/indemnite-conges` (`paie.calculer`).
async fn calculer_indemnite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CalculerIndemniteCongesBody>,
) -> Res<Json<IndemniteCongesDto>> {
    st.ent
        .paie_indemnite_conges_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/employeurs/{id}/provision-conges` (`paie.bulletins.lire`).
async fn provisions(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ProvisionCongesDto>>> {
    st.ent
        .paie_provisions_conges_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/employeurs/{id}/provision-conges` (`paie.calculer`).
async fn calculer_provision(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CalculerProvisionBody>,
) -> Res<Json<ProvisionCongesDto>> {
    st.ent
        .paie_provision_conges_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
