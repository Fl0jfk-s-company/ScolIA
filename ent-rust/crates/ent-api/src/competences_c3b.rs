//! Routes du lot C3b du socle 22 (compétences) : éléments du programme travaillés.
//!
//! L'autorité est `ent-db` (`competences_c3b.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, put};
use axum::{Json, Router};
use ent_db::competences_c3b::{ElementsTravaillesVue, RenseignerElements};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/competences/classes/{id}/elements-travailles", get(liste))
        .route("/competences/elements-travailles", put(renseigner))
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

#[derive(Deserialize)]
struct Periode {
    periode_id: Uuid,
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<ElementsTravaillesVue>>> {
    json(
        st.ent
            .competences_elements_travailles_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                p.periode_id,
            )
            .await,
    )
}

async fn renseigner(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<RenseignerElements>,
) -> Res<Json<ElementsTravaillesVue>> {
    json(
        st.ent
            .competences_elements_travailles_renseigner_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                c,
            )
            .await,
    )
}
