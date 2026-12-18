//! Routes de RH19b (socle 49) : journal de paie d'un calcul validé et taxe sur les salaires.
//!
//! L'autorité est `ent-db` (`paie_rh19b.rs`) : droits `paie.calculer` et `paie.bulletins.lire`, valeurs lues au référentiel validé.
//! **Aucun contrôle de rôle codé en dur ici.** Données de paie : jamais en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh19b::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/calculs/{id}/journal", get(journal))
        .route(
            "/paie/employeurs/{id}/taxe-salaires",
            get(taxes).post(calculer_taxe),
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

/// `GET /paie/calculs/{id}/journal` (`paie.bulletins.lire`).
async fn journal(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<JournalPaieDto>> {
    st.ent
        .paie_journal_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/employeurs/{id}/taxe-salaires` (`paie.bulletins.lire`).
async fn taxes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<TaxeSalairesDto>>> {
    st.ent
        .paie_taxes_salaires_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/employeurs/{id}/taxe-salaires` (`paie.calculer`).
async fn calculer_taxe(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CalculerTaxeSalairesBody>,
) -> Res<Json<TaxeSalairesDto>> {
    st.ent
        .paie_taxe_salaires_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
