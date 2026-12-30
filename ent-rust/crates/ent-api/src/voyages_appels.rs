//! Routes `/voyages/{id}/appel/fiche`, (socle 42, VOY-203 : fiche d'appel mise en cache sur le téléphone ; la synchro des appels est dans `voyages.rs`, lot V6a).
//!
//! Aucune règle ici : droit (porteur ou encadrant de la sortie), état de la sortie, appartenance de l'étape et des participants,
//! idempotence par `operation_id`, journal et événements sont dans `ent-db` (`voyages_appels_repo.rs`). Rien n'est mis en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use ent_db::voyages_appels_repo::FicheAppel;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/voyages/{id}/appel/fiche", get(fiche))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

async fn fiche(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FicheAppel>> {
    Ok(Json(
        s.ent
            .voyage_appel_fiche(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}
