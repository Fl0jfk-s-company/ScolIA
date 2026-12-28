//! Routes de la **mobilité internationale** des stages (socle 39, lot ST9). L'autorité est `ent-db`
//! (`stages_mobilite.rs`).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::Acteur;
use ent_types::stages_mobilite::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/stages/dossiers/{id}/mobilite",
            get(mobilite).put(declarer),
        )
        .route("/stages/dossiers/{id}/mobilite/retrait", post(retirer))
        .route("/stages/dossiers/{id}/mobilite/pieces/{code}", put(piece))
        .route("/stages/dossiers/{id}/mobilite/contacts", put(contacts))
        .route("/stages/dossiers/{id}/mobilite/depart", post(depart))
        .route("/stages/organismes/{id}/etranger", put(etranger))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn mobilite(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<MobiliteDto>> {
    s.ent
        .mobilite_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn declarer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeclarerMobiliteBody>,
) -> Res<StatusCode> {
    s.ent
        .declarer_mobilite_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetirerMobiliteBody>,
) -> Res<StatusCode> {
    s.ent
        .retirer_mobilite_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn piece(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, code)): Path<(Uuid, String)>,
    Json(b): Json<PieceMobiliteBody>,
) -> Res<StatusCode> {
    s.ent
        .piece_mobilite_stage_for_actor(&acteur(&se), id, &code, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn contacts(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContactsUrgenceBody>,
) -> Res<StatusCode> {
    s.ent
        .contacts_urgence_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn depart(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .depart_mobilite_stage_for_actor(&acteur(&se), id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn etranger(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OrganismeEtrangerBody>,
) -> Res<StatusCode> {
    s.ent
        .organisme_etranger_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
