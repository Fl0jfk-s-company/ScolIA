//! Routes de RH13e (socle 49) : périodes d'annualisation et régularisation de fin de période.
//!
//! L'autorité est `ent-db` (`paie_rh13e.rs`) : droits `paie.calculer` et `paie.bulletins.lire`, jamais pour sa propre paie (R-RH41),
//! valeurs lues au référentiel validé. **Aucun contrôle de rôle codé en dur ici.** Données de paie : jamais en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh13e::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/rh/salaries/{id}/annualisations",
            get(annualisations).post(declarer),
        )
        .route("/rh/annualisations/{id}/annuler", post(annuler))
        .route(
            "/rh/annualisations/{id}/regularisation",
            get(regularisations).post(calculer),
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

/// `GET /rh/salaries/{id}/annualisations` (`paie.bulletins.lire`).
async fn annualisations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AnnualisationDto>>> {
    st.ent
        .paie_annualisations_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/annualisations` (`paie.calculer`).
async fn declarer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeclarerAnnualisationBody>,
) -> Res<Json<AnnualisationDto>> {
    st.ent
        .paie_annualisation_declarer_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/annualisations/{id}/annuler` (`paie.calculer`).
async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AnnualisationDto>> {
    st.ent
        .paie_annualisation_annuler_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/annualisations/{id}/regularisation` (`paie.bulletins.lire`).
async fn regularisations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RegularisationDto>>> {
    st.ent
        .paie_regularisations_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/annualisations/{id}/regularisation` (`paie.calculer`) : proposition, rien d'appliqué au bulletin.
async fn calculer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CalculerRegularisationBody>,
) -> Res<Json<RegularisationDto>> {
    st.ent
        .paie_regularisation_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
