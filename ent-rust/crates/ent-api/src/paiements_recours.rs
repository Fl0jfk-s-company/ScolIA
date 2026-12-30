//! Routes du recours contre un co-signataire solidaire et du décès d'un co-signataire (socle 25, P13). L'autorité est
//! `ent-db` (`paiements_recours.rs`) : droits, conditions, gel, décision par une autre personne ; rien n'est envoyé.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_recours::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/recours-cosignataires", get(etat).post(proposer))
        .route("/paiements/recours-cosignataires/deces", post(deces))
        .route(
            "/paiements/recours-cosignataires/{id}/decision",
            post(decider),
        )
        .route("/paiements/recours-cosignataires/{id}/avis", post(aviser))
        .route(
            "/paiements/recours-cosignataires/{id}/annulation",
            post(annuler),
        )
}

async fn etat(State(s): State<AppState>, se: EntSession) -> Res<Json<RecoursEtatDto>> {
    s.ent
        .recours_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn proposer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ProposerRecoursBody>,
) -> Res<(StatusCode, Json<RecoursDto>)> {
    s.ent
        .proposer_recours_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderRecoursBody>,
) -> Res<Json<RecoursDto>> {
    s.ent
        .decider_recours_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn aviser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AviserRecoursBody>,
) -> Res<Json<RecoursDto>> {
    s.ent
        .aviser_recours_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerRecoursBody>,
) -> Res<Json<RecoursDto>> {
    s.ent
        .annuler_recours_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deces(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DecesCosignataireBody>,
) -> Res<StatusCode> {
    s.ent
        .constater_deces_cosignataire_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
