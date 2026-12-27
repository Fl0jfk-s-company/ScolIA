//! Routes du périscolaire, PS1, PS7 et PS8 : organisateurs, règles d'activité, réglage d'attribution, tirage et
//! reconduction. L'autorité est `ent-db` (`periscolaire_regles.rs`, `periscolaire_tirage.rs`,
//! `periscolaire_reconduction.rs`).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::periscolaire_regles::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/periscolaire/organisateurs",
            get(organisateurs).post(creer_organisateur),
        )
        .route("/periscolaire/reglage", get(reglage).put(definir_reglage))
        .route(
            "/periscolaire/activites/{id}/regles",
            get(regles).put(definir_regles),
        )
        .route(
            "/periscolaire/activites/{id}/accords",
            post(actualiser_accords),
        )
        .route(
            "/periscolaire/activites/{id}/attribution",
            get(tirage).post(attribuer),
        )
        .route("/periscolaire/reconduction", post(reconduire))
}

async fn organisateurs(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<OrganisateurDto>>> {
    s.ent
        .organisateurs_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_organisateur(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerOrganisateurBody>,
) -> Res<(StatusCode, Json<OrganisateurDto>)> {
    s.ent
        .creer_organisateur_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn reglage(State(s): State<AppState>, se: EntSession) -> Res<Json<ReglagePeriscolaireDto>> {
    s.ent
        .reglage_periscolaire_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn definir_reglage(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglagePeriscolaireDto>,
) -> Res<Json<ReglagePeriscolaireDto>> {
    s.ent
        .definir_reglage_periscolaire_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regles(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ReglesActiviteDto>> {
    s.ent
        .regles_activite_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn definir_regles(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReglesActiviteBody>,
) -> Res<Json<ReglesActiviteDto>> {
    s.ent
        .definir_regles_activite_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

/// Rend le nombre d'inscriptions qui ont avancé.
async fn actualiser_accords(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<i64>> {
    s.ent
        .actualiser_accords_activite_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn tirage(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AttributionDto>> {
    s.ent
        .tirage_activite_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn attribuer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AttributionBody>,
) -> Res<Json<AttributionDto>> {
    s.ent
        .attribuer_places_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reconduire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReconduireBody>,
) -> Res<Json<ResultatReconductionDto>> {
    s.ent
        .reconduire_activites_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}
