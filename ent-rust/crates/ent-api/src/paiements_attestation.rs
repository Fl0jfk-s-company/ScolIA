//! Routes des attestations (socle 25, lot P10). Préfixe `/paiements`. L'autorité est `ent-db` (`paiements_attestation.rs`) :
//! le guichet (`paiements.attestation`, `paiements.lire`) délivre et lit pour tout compte, un payeur seulement pour les comptes
//! dont il est payeur. Types : `ent_types::paiements_attestation`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use ent_types::paiements_attestation::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/attestations", get(lister).post(delivrer))
        .route("/paiements/attestations/{id}", get(lire))
        .route("/paiements/mes-attestations", get(mes_attestations))
}

#[derive(Deserialize)]
struct Filtre {
    foyer_id: Uuid,
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<AttestationDto>>> {
    s.ent
        .attestations_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn delivrer(
    State(s): State<AppState>,
    se: EntSession,
    Json(d): Json<AttestationDemande>,
) -> Res<(StatusCode, Json<AttestationDto>)> {
    s.ent
        .attestation_delivrer_for_actor(se.etablissement_id, se.user_id, &se.role, &d)
        .await
        .map(|a| (StatusCode::CREATED, Json(a)))
        .map_err(map_db)
}

async fn lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AttestationDto>> {
    s.ent
        .attestation_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_attestations(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<AttestationDto>>> {
    s.ent
        .mes_attestations(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}
