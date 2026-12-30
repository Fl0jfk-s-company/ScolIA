//! Routes du lot OR10 du socle 37 (orientation) : tableaux de pilotage et fil de parcours (ORI-350 à 352).
//!
//! L'autorité est `ent-db` (`orientation_or10.rs`) : lecture seule, **aucun contrôle de rôle codé en dur ici**, aucune réponse mise en cache.

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use ent_db::orientation_or10::{EvenementFil, LigneNiveau, LigneTableau};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/orientation/tableau/eleves", get(tableau_pp))
        .route("/orientation/tableau/niveaux", get(tableau_direction))
        .route("/orientation/fil", get(fil))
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

#[derive(Debug, Deserialize)]
struct Filtre {
    #[serde(default)]
    a_relancer: bool,
}

#[derive(Debug, Deserialize)]
struct Cible {
    eleve_id: Option<Uuid>,
}

async fn tableau_pp(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<LigneTableau>>> {
    json(
        st.ent
            .orientation_tableau_pp_for_actor(s.etablissement_id, s.user_id, &s.role, f.a_relancer)
            .await,
    )
}

async fn tableau_direction(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<LigneNiveau>>> {
    json(
        st.ent
            .orientation_tableau_direction_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn fil(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Cible>,
) -> Res<Json<Vec<EvenementFil>>> {
    json(
        st.ent
            .orientation_fil_for_actor(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await,
    )
}
