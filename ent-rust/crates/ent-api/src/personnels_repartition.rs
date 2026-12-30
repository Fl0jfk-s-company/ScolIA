//! Routes de la préparation de la répartition de l'année suivante (socle 6, lot P8). Préfixe
//! `/personnels/repartition`. L'autorité est `ent-db` (`personnels_repartition.rs`) : droit `services.gerer` (lecture comprise) ;
//! cloisonnement par établissement. Types : `ent_types::personnels_repartition`.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::personnels_repartition::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/personnels/repartition/reconduction", post(reconduire))
        .route("/personnels/repartition/reconduction/apercu", post(apercu))
        .route("/personnels/repartition/comparaison", get(comparer))
        .route("/personnels/repartition/ouverture", post(ouvrir))
}

#[derive(Deserialize)]
struct Annees {
    source: Uuid,
    cible: Uuid,
}

async fn apercu(
    State(state): State<AppState>,
    session: EntSession,
    Json(b): Json<ReconduireRepartitionBody>,
) -> Res<Json<ReconductionDto>> {
    state
        .ent
        .apercu_reconduction_for_actor(session.etablissement_id, session.user_id, &session.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reconduire(
    State(state): State<AppState>,
    session: EntSession,
    Json(b): Json<ReconduireRepartitionBody>,
) -> Res<(StatusCode, Json<ReconductionDto>)> {
    state
        .ent
        .reconduire_repartition_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b,
        )
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn comparer(
    State(state): State<AppState>,
    session: EntSession,
    Query(a): Query<Annees>,
) -> Res<Json<ComparaisonRepartitionDto>> {
    state
        .ent
        .comparaison_repartition_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            a.source,
            a.cible,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ouvrir(
    State(state): State<AppState>,
    session: EntSession,
    Json(b): Json<OuvrirRepartitionBody>,
) -> Res<Json<OuvertureRepartitionDto>> {
    state
        .ent
        .ouvrir_repartition_for_actor(session.etablissement_id, session.user_id, &session.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}
