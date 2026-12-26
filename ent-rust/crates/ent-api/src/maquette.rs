//! Routes de la maquette, de la dotation et des exports de structure (socle 5, lots S10 et S11). Droits et
//! validations dans `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_db::maquette::{DotationSaisie, MaquetteSaisie, TableauHeures};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/structure/heures", get(tableau))
        .route("/structure/maquette", post(definir))
        .route("/structure/maquette/{id}", delete(retirer))
        .route("/structure/dotation", post(doter))
        .route("/structure/dotation/{id}/annuler", post(annuler))
        .route("/structure/exports/{quoi}", get(exporter))
}

#[derive(Debug, Deserialize)]
struct Annee {
    annee_id: Uuid,
}

async fn tableau(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<TableauHeures>> {
    Ok(Json(
        s.ent
            .structure_heures(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn definir(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<MaquetteSaisie>,
) -> Res<StatusCode> {
    s.ent
        .structure_maquette_definir(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_maquette_retirer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn doter(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<DotationSaisie>,
) -> Res<StatusCode> {
    s.ent
        .structure_dotation_ajouter(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_dotation_annuler(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn exporter(
    State(s): State<AppState>,
    session: EntSession,
    Path(quoi): Path<String>,
    Query(q): Query<Annee>,
) -> Res<impl IntoResponse> {
    let csv = s
        .ent
        .structure_export_csv(&acteur(&session), q.annee_id, &quoi)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"structure-{quoi}.csv\""),
            ),
        ],
        csv,
    ))
}
