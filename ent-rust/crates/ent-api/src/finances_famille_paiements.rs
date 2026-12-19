//! Route des reçus et de l'attestation de paiement (socle 25, P10 / P-W6) : `GET /finances/famille/paiements`.
//! Réservée au payeur du foyer ; l'autorité est `ent-db` (`finances_famille_paiements.rs`). Lecture seule.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_types::finances::PaiementsFamilleDto;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new().route("/finances/famille/paiements", get(paiements))
}

#[derive(Deserialize)]
struct Filtre {
    foyer_id: Uuid,
    du: NaiveDate,
    au: NaiveDate,
}

async fn paiements(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<PaiementsFamilleDto>> {
    Ok(Json(
        st.ent
            .paiements_famille(s.etablissement_id, s.user_id, f.foyer_id, f.du, f.au)
            .await
            .map_err(map_db)?,
    ))
}
