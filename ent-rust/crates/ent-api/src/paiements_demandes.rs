//! Report d'échéance et prévenance (socle 25, PAY-216, PAY-217). Droits et règles : `ent-db/src/paiements_demandes.rs`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_demandes::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/mes-demandes", get(miennes).post(demander))
        .route("/paiements/demandes", get(toutes))
        .route("/paiements/demandes/reglage", get(reglage).post(regler))
        .route("/paiements/demandes/{id}/decision", post(decider))
        .route("/paiements/demandes/{id}/levee", post(lever))
}

async fn miennes(State(s): State<AppState>, se: EntSession) -> Res<Json<MesDemandesDto>> {
    s.ent
        .mes_demandes_paiement(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemanderBody>,
) -> Res<Json<MesDemandesDto>> {
    s.ent
        .demander_paiement_famille(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn toutes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<DemandeDto>>> {
    s.ent
        .demandes_paiement_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderBody>,
) -> Res<Json<Vec<DemandeDto>>> {
    s.ent
        .decider_demande_paiement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lever(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LeverBody>,
) -> Res<Json<Vec<DemandeDto>>> {
    s.ent
        .lever_demande_paiement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reglage(State(s): State<AppState>, se: EntSession) -> Res<Json<ReglageDemandesDto>> {
    s.ent
        .reglage_demandes_paiement_for_actor(se.etablissement_id, se.user_id, &se.role, None)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglageDemandesDto>,
) -> Res<Json<ReglageDemandesDto>> {
    s.ent
        .reglage_demandes_paiement_for_actor(se.etablissement_id, se.user_id, &se.role, Some(&b))
        .await
        .map(Json)
        .map_err(map_db)
}
