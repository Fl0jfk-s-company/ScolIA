//! Traduction des messages aux familles (I-015) : routes. Les règles sont dans `ent-db/msg_traductions.rs`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::traduction::{
    AttestationAipdBody, ReglageTraductionBody, ReglageTraductionDto, TraductionDto,
};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::ia_envoi::{fournisseur, mistral};
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/messages/fils/{fil}/messages/{id}/traduction",
            post(traduire),
        )
        .route(
            "/messages/fils/{fil}/messages/{id}/traduction/signaler",
            post(signaler),
        )
        .route(
            "/messagerie/traduction/reglage",
            get(reglage).put(parametrer),
        )
        .route("/ia/attestation-aipd", post(attester))
}

async fn traduire(
    State(s): State<AppState>,
    se: EntSession,
    Path((fil, message)): Path<(Uuid, Uuid)>,
) -> Res<Json<TraductionDto>> {
    let f = fournisseur();
    s.ent
        .msg_traduire(
            se.etablissement_id,
            se.user_id,
            &se.role,
            fil,
            message,
            f.as_deref().map(|f| f as &dyn ent_ia::Fournisseur),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn signaler(
    State(s): State<AppState>,
    se: EntSession,
    Path((fil, message)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .msg_traduction_signaler(se.etablissement_id, se.user_id, &se.role, fil, message)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reglage(State(s): State<AppState>, se: EntSession) -> Res<Json<ReglageTraductionDto>> {
    s.ent
        .msg_traduction_reglage(se.etablissement_id, &se.role, mistral().is_some())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn parametrer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglageTraductionBody>,
) -> Res<Json<ReglageTraductionDto>> {
    s.ent
        .msg_traduction_parametrer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b,
            mistral().is_some(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn attester(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AttestationAipdBody>,
) -> Res<StatusCode> {
    s.ent
        .ia_attester_aipd(se.etablissement_id, se.user_id, &se.role, b.attester)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
