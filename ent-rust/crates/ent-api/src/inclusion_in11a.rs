//! Routes du lot IN11a du socle 35 (inclusion) : pilotage en lecture (INC-260 à INC-263).
//!
//! L'autorité est `ent-db` (`inclusion_in11a.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use ent_db::inclusion_in11a::{CelluleStat, ConformiteEleve, FiltreConformite, TableauCycle};
use ent_db::EntDbError;
use serde::Serialize;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/pilotage/cycle", get(cycle))
        .route("/inclusion/pilotage/statistiques", get(statistiques))
        .route("/inclusion/pilotage/conformite", get(conformite))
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

async fn cycle(State(st): State<AppState>, s: EntSession) -> Res<Json<TableauCycle>> {
    json(
        st.ent
            .inclusion_tableau_cycle_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn statistiques(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CelluleStat>>> {
    json(
        st.ent
            .inclusion_statistiques_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn conformite(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreConformite>,
) -> Res<Json<ConformiteEleve>> {
    json(
        st.ent
            .inclusion_conformite_for_actor(s.etablissement_id, s.user_id, &s.role, f)
            .await,
    )
}
