//! Routes `/transversaux` : programme des enseignements transversaux, positionnements et validation. Les droits sont
//! jugés par le service (responsable de domaine, direction, intervenant).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::transversaux::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/transversaux", get(ecran))
        .route("/transversaux/programme", post(installer))
        .route("/transversaux/domaines", post(creer_domaine))
        .route("/transversaux/domaines/{id}", put(modifier_domaine))
        .route("/transversaux/seances", post(creer_seance))
        .route(
            "/transversaux/seances/{id}",
            put(modifier_seance).delete(retirer_seance),
        )
        .route("/transversaux/positionnements", post(positionner))
        .route(
            "/transversaux/positionnements/{id}",
            put(modifier).delete(retirer),
        )
        .route("/transversaux/positionnements/{id}/decision", post(decider))
}

async fn ecran(State(s): State<AppState>, se: EntSession) -> Res<Json<EcranTransversauxDto>> {
    s.ent
        .transversaux_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn installer(State(s): State<AppState>, se: EntSession) -> Res<StatusCode> {
    s.ent
        .installer_programme_transversal_for_actor(se.etablissement_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn creer_domaine(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DomaineTrvBody>,
) -> Res<StatusCode> {
    s.ent
        .enregistrer_domaine_transversal_for_actor(se.etablissement_id, &se.role, None, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn modifier_domaine(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DomaineTrvBody>,
) -> Res<StatusCode> {
    s.ent
        .enregistrer_domaine_transversal_for_actor(se.etablissement_id, &se.role, Some(id), &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn creer_seance(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SeanceTrvBody>,
) -> Res<StatusCode> {
    s.ent
        .enregistrer_seance_transversale_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            None,
            &b,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn modifier_seance(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SeanceTrvBody>,
) -> Res<StatusCode> {
    s.ent
        .enregistrer_seance_transversale_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            Some(id),
            &b,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer_seance(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .retirer_seance_transversale_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn positionner(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PositionnerBody>,
) -> Res<StatusCode> {
    s.ent
        .positionner_transversal_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierPositionnementBody>,
) -> Res<StatusCode> {
    s.ent
        .modifier_positionnement_transversal_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionTrvBody>,
) -> Res<StatusCode> {
    s.ent
        .decider_positionnement_transversal_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .retirer_positionnement_transversal_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
