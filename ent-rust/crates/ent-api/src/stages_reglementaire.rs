//! Routes des **contrôles réglementaires** des stages (socle 39, lot ST2). L'autorité est `ent-db`
//! (`stages_reglementaire.rs`) : droits, verrou de version, aucune donnée médicale.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::stages::VersionBody;
use ent_types::stages_reglementaire::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/stages/derogations",
            get(derogations).post(declarer_derogation),
        )
        .route(
            "/stages/gratification-minimum",
            get(gratifications).post(ajouter_gratification),
        )
        .route(
            "/stages/dossiers/{id}/reglementaire",
            get(reglement).put(modifier_reglement),
        )
        .route("/stages/dossiers/{id}/aptitude", post(demander_aptitude))
        .route(
            "/stages/dossiers/{id}/habilitations",
            post(ajouter_habilitation),
        )
        .route("/stages/dossiers/{id}/nuit", post(autoriser_nuit))
        .route(
            "/stages/dossiers/{id}/derogation-exigence",
            post(deroger_exigence),
        )
        .route("/stages/aptitudes", get(aptitudes))
        .route("/stages/aptitudes/{id}", post(rendre_aptitude))
        .route("/stages/parapheur", get(parapheur))
}

async fn derogations(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<DerogationEtabDto>>> {
    s.ent
        .derogations_stage_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn declarer_derogation(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DeclarerDerogationBody>,
) -> Res<(StatusCode, Json<Vec<DerogationEtabDto>>)> {
    s.ent
        .declarer_derogation_stage_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn gratifications(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<GratificationMinimumDto>>> {
    s.ent
        .gratifications_minimales_stage_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ajouter_gratification(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<NouvelleGratificationBody>,
) -> Res<(StatusCode, Json<Vec<GratificationMinimumDto>>)> {
    s.ent
        .ajouter_gratification_minimale_stage_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b,
        )
        .await
        .map(|l| (StatusCode::CREATED, Json(l)))
        .map_err(map_db)
}

async fn reglement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ReglementStageDto>> {
    s.ent
        .reglement_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier_reglement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierReglementBody>,
) -> Res<Json<ReglementStageDto>> {
    s.ent
        .modifier_reglement_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander_aptitude(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ReglementStageDto>> {
    s.ent
        .demander_aptitude_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ajouter_habilitation(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjouterHabilitationBody>,
) -> Res<Json<ReglementStageDto>> {
    s.ent
        .ajouter_habilitation_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn autoriser_nuit(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VersionBody>,
) -> Res<Json<ReglementStageDto>> {
    s.ent
        .autoriser_nuit_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deroger_exigence(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DerogerExigenceBody>,
) -> Res<StatusCode> {
    s.ent
        .deroger_exigence_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn aptitudes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<AptitudeStageDto>>> {
    s.ent
        .aptitudes_a_rendre_stage_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rendre_aptitude(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RendreAptitudeBody>,
) -> Res<StatusCode> {
    s.ent
        .rendre_aptitude_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn parapheur(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ParapheurStageDto>>> {
    s.ent
        .parapheur_stage_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}
