//! Routes des procédures de surendettement (socle 25, lot P13). L'autorité est `ent-db` (`paiements_surendettement.rs`) :
//! droits, cloisonnement par établissement, état de créance figé, aucune donnée bancaire.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_surendettement::{
    DecisionSurendettementBody, DeclarerSurendettementBody, PoserBodaccBody, SurendettementDto,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

#[derive(Deserialize)]
struct Filtre {
    #[serde(default)]
    en_cours: bool,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/surendettement", get(liste).post(declarer))
        .route("/paiements/surendettement/{id}/bodacc", post(bodacc))
        .route("/paiements/surendettement/{id}/decision", post(decision))
}

async fn liste(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<SurendettementDto>>> {
    s.ent
        .surendettements_for_actor(se.etablissement_id, se.user_id, &se.role, f.en_cours)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn declarer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DeclarerSurendettementBody>,
) -> Res<(StatusCode, Json<SurendettementDto>)> {
    s.ent
        .declarer_surendettement_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn bodacc(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoserBodaccBody>,
) -> Res<Json<SurendettementDto>> {
    s.ent
        .poser_bodacc_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decision(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionSurendettementBody>,
) -> Res<Json<SurendettementDto>> {
    s.ent
        .decider_surendettement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}
