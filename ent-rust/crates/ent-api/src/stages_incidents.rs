//! Routes des **incidents d'un stage** (socle 39, lot ST3). L'autorité est `ent-db` (`stages_incidents.rs`).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::Acteur;
use ent_types::stages_incidents::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/stages/alertes-introuvables", get(alertes))
        .route("/stages/dossiers/{id}/incidents", get(incidents))
        .route(
            "/stages/dossiers/{id}/incidents/suspension",
            post(suspendre),
        )
        .route(
            "/stages/dossiers/{id}/incidents/interruption",
            post(interrompre),
        )
        .route("/stages/dossiers/{id}/incidents/rupture", post(rompre))
        .route("/stages/dossiers/{id}/incidents/reprise", post(reprendre))
        .route(
            "/stages/dossiers/{id}/incidents/jour-au-lycee",
            post(jour_au_lycee),
        )
        .route("/stages/dossiers/{id}/incidents/accidents", post(accident))
        .route(
            "/stages/dossiers/{id}/incidents/accidents/{accident}/piece",
            post(piece),
        )
        .route(
            "/stages/dossiers/{id}/incidents/interdiction-organisme",
            post(interdire),
        )
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn alertes(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<AlerteIntrouvableDto>>> {
    s.ent
        .alertes_introuvables_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn incidents(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<IncidentsStageDto>> {
    s.ent
        .incidents_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn arreter(
    s: AppState,
    se: EntSession,
    id: Uuid,
    type_arret: &str,
    b: ArretStageBody,
) -> Res<StatusCode> {
    s.ent
        .arreter_stage_for_actor(&acteur(&se), id, type_arret, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn suspendre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArretStageBody>,
) -> Res<StatusCode> {
    arreter(s, se, id, "suspension", b).await
}

async fn interrompre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArretStageBody>,
) -> Res<StatusCode> {
    arreter(s, se, id, "interruption", b).await
}

async fn rompre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArretStageBody>,
) -> Res<StatusCode> {
    arreter(s, se, id, "rupture", b).await
}

async fn reprendre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<JourStageBody>,
) -> Res<StatusCode> {
    s.ent
        .reprendre_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn jour_au_lycee(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<JourStageBody>,
) -> Res<StatusCode> {
    s.ent
        .jour_au_lycee_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn accident(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AccidentStageBody>,
) -> Res<StatusCode> {
    s.ent
        .ouvrir_accident_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn piece(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, accident)): Path<(Uuid, Uuid)>,
    Json(b): Json<JourStageBody>,
) -> Res<StatusCode> {
    s.ent
        .piece_accident_stage_for_actor(&acteur(&se), id, accident, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn interdire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InterdireOrganismeStageBody>,
) -> Res<StatusCode> {
    s.ent
        .interdire_organisme_du_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
