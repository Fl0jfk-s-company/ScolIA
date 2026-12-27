//! Routes du lot X16 (socle 10) : import d'un fichier aSc Timetables ou FET en proposition, export
//! de la structure. Droits et règles dans `ent-db` (`edt_logiciels.rs`).

use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use ent_types::edt::{ExportEdtDto, ImportEdtLogicielBody, PropositionEdtDto};
use serde::Deserialize;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Corps le plus gros admis : un fichier de 8 Mo en base64, et les correspondances.
const CORPS_MAX: usize = 12 * 1024 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/edt/logiciels/import",
            post(importer).layer(DefaultBodyLimit::max(CORPS_MAX)),
        )
        .route("/edt/logiciels/export", get(exporter))
}

async fn importer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ImportEdtLogicielBody>,
) -> Res<Json<PropositionEdtDto>> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_b64.as_bytes())
        .map_err(|_| (StatusCode::BAD_REQUEST, "Fichier illisible.".to_string()))?;
    s.ent
        .importer_edt_logiciel_for_actor(
            session.etablissement_id,
            &session.role,
            session.user_id,
            &b.format,
            &octets,
            &b.correspondances,
            b.dry_run,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ExportQuery {
    format: String,
}

async fn exporter(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ExportQuery>,
) -> Res<Json<ExportEdtDto>> {
    s.ent
        .exporter_edt_structure_for_actor(session.etablissement_id, &session.role, &q.format)
        .await
        .map(Json)
        .map_err(map_db)
}
