//! Routes du lot RH-S1 du socle 49 (paie) : l'espace du salarié, en lecture (« mes échéances », « mes visites »).
//!
//! L'autorité est `ent-db` (`paie_moi.rs`) : le salarié est retrouvé par sa session, jamais par un identifiant du corps ;
//! l'avis d'une visite ne sort jamais. **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_moi::{MaVisiteDto, MonEcheanceDto};

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/moi/echeances", get(mes_echeances))
        .route("/rh/moi/visites", get(mes_visites))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /rh/moi/echeances` : mes échéances ouvertes (celles qui me concernent).
async fn mes_echeances(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<MonEcheanceDto>>> {
    st.ent
        .rh_mes_echeances_a(s.etablissement_id, s.user_id, Utc::now().date_naive())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/moi/visites` : mes visites, sans l'avis.
async fn mes_visites(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MaVisiteDto>>> {
    st.ent
        .rh_mes_visites_a(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}
