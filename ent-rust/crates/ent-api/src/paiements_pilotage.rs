//! Route du pilotage agrégé des paiements (socle 25, lot P11). L'autorité est `ent-db` (`paiements_pilotage.rs`) : droit
//! `facturation.pilotage`, cloisonnement par établissement, aucune donnée nominative.

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use ent_types::paiements_pilotage::PilotagePaiementsDto;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new().route("/paiements/pilotage", get(pilotage))
}

async fn pilotage(State(s): State<AppState>, se: EntSession) -> Res<Json<PilotagePaiementsDto>> {
    s.ent
        .pilotage_paiements_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}
