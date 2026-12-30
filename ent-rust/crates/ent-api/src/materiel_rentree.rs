//! Routes `/materiel/rentree*` du socle 44, lot RM8. Aucune règle ici : droits et cloisonnement sont dans `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::materiel_rentree::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/materiel/rentree", get(tableau))
        .route("/materiel/rentree/reglage", post(regler))
        .route("/materiel/rentree/besoins", post(besoin_creer))
        .route("/materiel/rentree/besoins/{id}", post(besoin_modifier))
        .route("/materiel/rentree/taches", post(tache_creer))
        .route("/materiel/rentree/taches/preparer", post(preparer))
        .route("/materiel/rentree/taches/{id}/fait", post(fait))
}

#[derive(Deserialize)]
struct Filtre {
    annee_id: Option<Uuid>,
}

async fn tableau(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<RentreeTableauDto>> {
    Ok(Json(
        s.ent
            .rentree_tableau(&acteur(&session), f.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn regler(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RentreeReglageDto>,
) -> Res<StatusCode> {
    s.ent
        .rentree_regler(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn besoin_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RentreeBesoinSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .rentree_besoin_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn besoin_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RentreeBesoinModifDto>,
) -> Res<StatusCode> {
    s.ent
        .rentree_besoin_modifier(&acteur(&session), id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn tache_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RentreeTacheSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .rentree_tache_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn preparer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RentreePreparerDto>,
) -> Res<StatusCode> {
    s.ent
        .rentree_preparer(&acteur(&session), b.annee_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn fait(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RentreeFaitDto>,
) -> Res<StatusCode> {
    s.ent
        .rentree_tache_fait(&acteur(&session), id, b.fait)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
