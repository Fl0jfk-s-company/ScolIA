//! Routes des plans d'apurement, dossiers de recouvrement et tableau des impayés (socle 25, lots P6b et P6c) : préfixes
//! `/paiements/plans`, `/paiements/mes-plans`, `/paiements/dossiers`, `/paiements/tableau-impayes`. L'autorité est `ent-db`
//! (`paiements_plans.rs`) : droits (lecture, gestion, N3), signature par le seul payeur, cloisonnement par foyer, journal.
//! Types : `ent_types::paiements_plans`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_plans::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/plans", get(plans).post(proposer))
        .route("/paiements/plans/evaluation", post(evaluer))
        .route("/paiements/plans/{id}/retenue", post(retenir))
        .route("/paiements/plans/{id}/refus", post(refuser))
        .route("/paiements/plans/{id}/revocation", post(revoquer))
        .route("/paiements/plans/{id}/maintien", post(maintenir))
        .route("/paiements/mes-plans", get(mes_plans))
        .route("/paiements/mes-plans/demande", post(demander))
        .route("/paiements/mes-plans/{id}/signature", post(signer))
        .route("/paiements/mes-plans/{id}/refus", post(refuser_famille))
        .route("/paiements/dossiers", get(dossiers).post(preparer))
        .route("/paiements/dossiers/purge", post(purger))
        .route("/paiements/dossiers/{id}/decision", post(decider))
        .route("/paiements/dossiers/{id}/envoi", post(envoyer))
        .route("/paiements/dossiers/{id}/cloture", post(clore))
        .route("/paiements/tableau-impayes", get(tableau))
}

#[derive(Deserialize)]
struct Filtre {
    foyer_id: Option<Uuid>,
}

async fn plans(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<PlanDto>>> {
    s.ent
        .plans_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn proposer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ProposerPlanBody>,
) -> Res<(StatusCode, Json<PlanDto>)> {
    s.ent
        .proposer_plan_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn evaluer(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<RapportEvaluationPlansDto>> {
    s.ent
        .evaluer_plans_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retenir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PlanDto>> {
    s.ent
        .accepter_demande_plan_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn refuser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<PlanDto>> {
    s.ent
        .refuser_plan_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn revoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<PlanDto>> {
    s.ent
        .revoquer_plan_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn maintenir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<PlanDto>> {
    s.ent
        .maintenir_plan_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_plans(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<PlanDto>>> {
    s.ent
        .plans_famille_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemanderPlanBody>,
) -> Res<(StatusCode, Json<PlanDto>)> {
    s.ent
        .demander_plan_famille(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn signer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerPlanBody>,
) -> Res<Json<PlanDto>> {
    s.ent
        .signer_plan_famille(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn refuser_famille(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PlanDto>> {
    s.ent
        .refuser_plan_famille(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossiers(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<DossierDto>>> {
    s.ent
        .dossiers_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preparer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PreparerDossierBody>,
) -> Res<(StatusCode, Json<DossierDto>)> {
    s.ent
        .preparer_dossier_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<DossierDto>> {
    s.ent
        .decider_dossier_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn envoyer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EnvoyerDossierBody>,
) -> Res<Json<DossierDto>> {
    s.ent
        .envoyer_dossier_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn clore(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CloreDossierBody>,
) -> Res<Json<DossierDto>> {
    s.ent
        .clore_dossier_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn purger(State(s): State<AppState>, se: EntSession) -> Res<Json<RapportPurgeDto>> {
    s.ent
        .purger_dossiers_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn tableau(State(s): State<AppState>, se: EntSession) -> Res<Json<TableauImpayesDto>> {
    s.ent
        .tableau_impayes_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}
