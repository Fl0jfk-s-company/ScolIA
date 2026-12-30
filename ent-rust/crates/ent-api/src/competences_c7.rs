//! Routes du lot C7a du socle 22 (compétences) : échelle propre à un élément (CECRL, LSL, acquis).
//!
//! L'autorité est `ent-db` (`competences_c7.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en
//! cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::competences_c7::EchelleElement;
use ent_db::competences_c7b::{AdapterElement, ElementAdapteVue};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/competences/elements/{id}/echelle", get(lire).put(definir))
        .route("/competences/elements/{id}/adaptation", post(adapter))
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
struct DefinirBody {
    /// `cecrl`, `lsl` ou `acquis` ; absent ou nul : l'élément suit l'échelle de l'année.
    echelle: Option<String>,
}

async fn lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EchelleElement>> {
    json(
        st.ent
            .competences_element_echelle_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn definir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DefinirBody>,
) -> Res<Json<EchelleElement>> {
    json(
        st.ent
            .competences_element_echelle_definir_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                b.echelle,
            )
            .await,
    )
}

async fn adapter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<AdapterElement>,
) -> Res<Json<ElementAdapteVue>> {
    json(
        st.ent
            .competences_element_adapter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}
