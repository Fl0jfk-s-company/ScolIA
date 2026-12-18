//! Routes du lot SO9 du socle 36 : liaisons (pastille de suivi, statistiques). L'autorité est `ent-db` (`suivi_so9.rs`). Aucun
//! contrôle de rôle codé en dur ici. Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{Datelike, Utc};
use ent_db::suivi_so9::{StatistiquesSuivi, SuiviExiste};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/suivi/liaisons/pastille/{eleve}", get(pastille))
        .route("/suivi/liaisons/statistiques", get(statistiques))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

#[derive(Debug, Deserialize)]
struct Annee {
    annee: Option<i32>,
}

async fn pastille(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<SuiviExiste>> {
    st.ent
        .so9_suivi_existe(s.etablissement_id, s.user_id, &s.role, eleve)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn statistiques(
    State(st): State<AppState>,
    s: EntSession,
    Query(a): Query<Annee>,
) -> Res<Json<StatistiquesSuivi>> {
    let annee = a.annee.unwrap_or_else(|| Utc::now().year());
    st.ent
        .so9_statistiques(s.etablissement_id, s.user_id, &s.role, annee)
        .await
        .map(Json)
        .map_err(map_db)
}
