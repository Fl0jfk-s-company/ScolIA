//! Routes `/agenda/programmes*` (socle 19, lot AG6b). L'autorité est `ent-db::agenda_programmes`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::agenda_programmes::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/agenda/programmes", get(liste).post(creer))
        .route("/agenda/programmes/{id}", get(lire))
        .route("/agenda/programmes/{id}/responsables", put(responsables))
        .route("/agenda/programmes/{id}/seances", post(seance))
        .route("/agenda/programme-seances/{id}/positionnements", post(positionner))
        .route("/agenda/positionnements/{id}", put(reviser))
        .route("/agenda/positionnements/{id}/decision", post(decider))
        .route("/agenda/positionnements/{id}/retirer", post(retirer))
}

async fn liste(State(s): State<AppState>, se: EntSession) -> Res<ListeProgrammes> {
    s.ent
        .programmes_lister(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouveauProgramme>,
) -> Res<ProgrammeDetail> {
    s.ent
        .programme_creer(se.etablissement_id, se.user_id, &se.role, n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ProgrammeDetail> {
    s.ent
        .programme_lire(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn responsables(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ResponsablesProgramme>,
) -> Res<ProgrammeDetail> {
    s.ent
        .programme_responsables(se.etablissement_id, se.user_id, &se.role, id, r)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn seance(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleSeanceType>,
) -> Res<ProgrammeDetail> {
    s.ent
        .programme_seance_ajouter(se.etablissement_id, se.user_id, &se.role, id, n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn positionner(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<SaisiePositionnement>,
) -> Res<ProgrammeDetail> {
    s.ent
        .programme_positionner(se.etablissement_id, se.user_id, &se.role, id, n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reviser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<SaisiePositionnement>,
) -> Res<ProgrammeDetail> {
    s.ent
        .programme_reviser(se.etablissement_id, se.user_id, &se.role, id, n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DecisionPositionnement>,
) -> Res<ProgrammeDetail> {
    s.ent
        .programme_decider(se.etablissement_id, se.user_id, &se.role, id, d)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<RetraitPositionnement>,
) -> Res<ProgrammeDetail> {
    s.ent
        .programme_retirer(se.etablissement_id, se.user_id, &se.role, id, r)
        .await
        .map(Json)
        .map_err(map_db)
}
