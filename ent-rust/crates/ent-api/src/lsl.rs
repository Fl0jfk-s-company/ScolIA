//! Livret scolaire du lycée (socle 23, lot B11). L'autorité est `ent-db` (`lsl.rs`) : **aucun contrôle de rôle ici**.
//! Aucune réponse n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_db::EntDbError;
use ent_types::lsl::*;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/lsl/mes-cours", get(mes_cours))
        .route("/lsl/appreciations", post(appreciation))
        .route("/lsl/classes", get(classes))
        .route("/lsl/classes/{id}", get(suivi))
        .route("/lsl/classes/{id}/tableur", get(tableur))
        .route("/lsl/eleves/{id}/engagements", post(engagement_ajouter))
        .route("/lsl/engagements/{id}", delete(engagement_retirer))
        .route("/lsl/eleves/{id}/visa", post(viser))
        .route("/lsl/moi", get(moi))
        .route("/lsl/eleves/{id}/explications", post(demander))
        .route("/lsl/explications/{id}/reponse", post(repondre))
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

fn fait(r: Result<(), EntDbError>) -> Res<Json<serde_json::Value>> {
    r.map(|()| Json(serde_json::json!({}))).map_err(map_db)
}

async fn mes_cours(State(app): State<AppState>, s: EntSession) -> Res<Json<Vec<LslCoursDto>>> {
    json(
        app.ent
            .lsl_mes_cours_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn appreciation(
    State(app): State<AppState>,
    s: EntSession,
    Json(b): Json<LslAppreciationSaisieDto>,
) -> Res<Json<serde_json::Value>> {
    fait(
        app.ent
            .lsl_appreciation_enregistrer_for_actor(s.etablissement_id, s.user_id, &s.role, b)
            .await,
    )
}

async fn classes(State(app): State<AppState>, s: EntSession) -> Res<Json<Vec<LslClasseDto>>> {
    json(
        app.ent
            .lsl_classes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn suivi(
    State(app): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LslSuiviDto>> {
    json(
        app.ent
            .lsl_suivi_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn tableur(
    State(app): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let csv = app
        .ent
        .lsl_export_csv_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"livret-aide-saisie.csv\"",
            ),
        ],
        format!("\u{feff}{csv}"),
    )
        .into_response())
}

async fn engagement_ajouter(
    State(app): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LslEngagementSaisieDto>,
) -> Res<Json<serde_json::Value>> {
    fait(
        app.ent
            .lsl_engagement_ajouter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &b.libelle,
            )
            .await,
    )
}

async fn engagement_retirer(
    State(app): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<serde_json::Value>> {
    fait(
        app.ent
            .lsl_engagement_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn viser(
    State(app): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LslVisaSaisieDto>,
) -> Res<Json<serde_json::Value>> {
    fait(
        app.ent
            .lsl_viser_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.avis)
            .await,
    )
}

async fn moi(State(app): State<AppState>, s: EntSession) -> Res<Json<Vec<LslMoiDto>>> {
    json(
        app.ent
            .lsl_moi_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn demander(
    State(app): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LslTexteDto>,
) -> Res<Json<serde_json::Value>> {
    fait(
        app.ent
            .lsl_demander_explication_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &b.texte,
            )
            .await,
    )
}

async fn repondre(
    State(app): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LslTexteDto>,
) -> Res<Json<serde_json::Value>> {
    fait(
        app.ent
            .lsl_repondre_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.texte)
            .await,
    )
}
