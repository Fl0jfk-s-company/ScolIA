//! Routes du socle 41, lot I9a « Argent : nuits du mois » : calcul des quantités transmises au 24 et lecture de la
//! version en vigueur. L'établissement et l'acteur viennent de la session ; `ent-db` vérifie les droits
//! (`internat.gerer`, ou `facturation.lire` en lecture). **Aucune route sans session.**

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::internat_argent::*;
use serde::Deserialize;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/internat/nuits-mois", get(lire))
        .route("/internat/nuits-mois/calculer", post(calculer))
}

#[derive(Debug, Deserialize)]
struct ParMois {
    mois: NaiveDate,
}

async fn lire(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParMois>,
) -> Res<Json<Vec<NuitsMoisDto>>> {
    Ok(Json(
        s.ent
            .nuits_mois_a(se.etablissement_id, se.user_id, &se.role, q.mois)
            .await
            .map_err(map_db)?,
    ))
}

async fn calculer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<NuitsMoisCalculerDto>,
) -> Res<Json<NuitsMoisResultatDto>> {
    Ok(Json(
        s.ent
            .calculer_nuits_mois_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}
