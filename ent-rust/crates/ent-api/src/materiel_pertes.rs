//! Routes `/materiel/pertes*` du socle 44, lot RM6. Aucune règle ici : voir `ent-db/materiel_pertes.rs`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::materiel_pertes::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/materiel/pertes", get(tableau).post(declarer))
        .route("/materiel/pertes/reglage", post(reglage))
        .route("/materiel/pertes/baremes", post(bareme))
        .route("/materiel/pertes/transmission", post(transmettre))
        .route("/materiel/pertes/{id}/calcul", post(calculer))
        .route("/materiel/pertes/{id}/decision", post(decider))
        .route("/materiel/pertes/{id}/contestation", post(contester))
        .route("/materiel/pertes/{id}/revue", post(revoir))
}

macro_rules! ok {
    ($e:expr) => {
        Ok(Json($e.await.map_err(map_db)?))
    };
}

async fn tableau(State(s): State<AppState>, session: EntSession) -> Res<Json<PertesTableauDto>> {
    ok!(s.ent.pertes_tableau(&acteur(&session)))
}

async fn declarer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<DeclarationPerteDto>,
) -> Res<Json<Uuid>> {
    ok!(s.ent.pertes_declarer(&acteur(&session), b))
}

async fn reglage(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ReglagePertesDto>,
) -> Res<Json<ReglagePertesDto>> {
    ok!(s.ent.pertes_reglage(&acteur(&session), b))
}

async fn bareme(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<BaremeSaisieDto>,
) -> Res<Json<Uuid>> {
    ok!(s.ent.pertes_bareme(&acteur(&session), b))
}

async fn transmettre(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<TransmissionPerteDto>,
) -> Res<Json<ExportPertesDto>> {
    ok!(s.ent.pertes_transmettre(&acteur(&session), b))
}

async fn calculer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CalculPerteDto>,
) -> Res<Json<PropositionPerteDto>> {
    ok!(s.ent.pertes_calculer(&acteur(&session), id, b))
}

async fn decider(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionPerteDto>,
) -> Res<Json<()>> {
    ok!(s.ent.pertes_decider(&acteur(&session), id, b))
}

async fn contester(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContestationPerteDto>,
) -> Res<Json<()>> {
    ok!(s.ent.pertes_contester(&acteur(&session), id, b))
}

async fn revoir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RevuePerteDto>,
) -> Res<Json<()>> {
    ok!(s.ent.pertes_revoir(&acteur(&session), id, b))
}
