//! Routes `/materiel/resa*` du socle 44, lot RM3. Aucune règle ici : voir `ent-db/materiel_resa.rs`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::materiel_resa::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/materiel/resa", get(tableau))
        .route("/materiel/resa/reglage", post(reglage))
        .route("/materiel/resa/vehicules", post(vehicule))
        .route("/materiel/resa/carnet", get(carnet))
        .route("/materiel/resa/mises-en-place", get(mises_en_place))
        .route("/materiel/resa/mises-en-place/{id}/faite", post(faite))
        .route("/materiel/resa/{id}/retirer", post(retirer))
        .route("/materiel/resa/{id}/rendre", post(rendre))
        .route("/materiel/resa/{id}/remplacements", get(remplacements))
        .route("/materiel/resa/{id}/remplacer", post(remplacer))
}

macro_rules! ok {
    ($e:expr) => {
        Ok(Json($e.await.map_err(map_db)?))
    };
}

async fn tableau(State(s): State<AppState>, session: EntSession) -> Res<Json<ResaTableauDto>> {
    ok!(s.ent.resa_tableau(&acteur(&session)))
}

async fn reglage(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ReglageResaDto>,
) -> Res<Json<ReglageResaDto>> {
    ok!(s.ent.resa_reglage(&acteur(&session), b))
}

async fn vehicule(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<VehiculeSaisieDto>,
) -> Res<Json<()>> {
    ok!(s.ent.resa_vehicule(&acteur(&session), b))
}

async fn carnet(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<CarnetLigneDto>>> {
    ok!(s.ent.resa_carnet(&acteur(&session)))
}

async fn mises_en_place(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<MiseEnPlaceDto>>> {
    ok!(s.ent.resa_mises_en_place(&acteur(&session)))
}

async fn faite(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<()>> {
    ok!(s.ent.resa_mise_en_place_faite(&acteur(&session), id))
}

async fn retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetraitSaisieDto>,
) -> Res<Json<()>> {
    ok!(s.ent.resa_retirer(&acteur(&session), id, b))
}

async fn rendre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RenduSaisieDto>,
) -> Res<Json<()>> {
    ok!(s.ent.resa_rendre(&acteur(&session), id, b))
}

async fn remplacements(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RemplacementDto>>> {
    ok!(s.ent.resa_remplacements(&acteur(&session), id))
}

async fn remplacer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemplacerDto>,
) -> Res<Json<()>> {
    ok!(s.ent.resa_remplacer(&acteur(&session), id, b))
}
