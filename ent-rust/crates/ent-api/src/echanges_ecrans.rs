//! Socle 9, lots X2c, X7 et X17 : historique des imports, contrôle avant export, registre et annuaire OneRoster.
//! L'autorité est `ent-db` (`echanges_ecrans.rs`).

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use ent_types::echanges_ecrans::{ExportTraceDto, LotImportResumeDto, PreControleExportDto};
use serde::Deserialize;

use crate::auth::EntSession;
use crate::routes::{map_db, tracer_acces};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/imports", get(historique))
        .route("/exports/pre-controle", get(pre_controle))
        .route("/exports/registre", get(registre))
        .route("/exports/oneroster.zip", get(oneroster))
}

async fn historique(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<LotImportResumeDto>>> {
    s.ent
        .imports_historique_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FiltreClasse {
    classe: Option<String>,
}

async fn pre_controle(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<FiltreClasse>,
) -> Res<Json<PreControleExportDto>> {
    s.ent
        .exports_precontrole_a(session.etablissement_id, session.user_id, &session.role, q.classe.as_deref())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn registre(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<ExportTraceDto>>> {
    s.ent
        .exports_registre_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn oneroster(State(s): State<AppState>, session: EntSession) -> Res<impl IntoResponse> {
    let octets = s
        .ent
        .exports_oneroster_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    // Fichier nominatif : tracé au journal des accès sensibles, comme les autres exports.
    tracer_acces(&s, &session, "export", "oneroster", "Annuaire OneRoster").await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"oneroster.zip\""),
            (header::CACHE_CONTROL, "no-store"),
        ],
        octets,
    ))
}
