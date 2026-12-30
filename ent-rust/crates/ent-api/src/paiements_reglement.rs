//! Routes des règlements, reçus et quittances (socle 25, lot P1d). Préfixe `/paiements`. L'autorité est `ent-db`
//! (`paiements_reglement.rs`) : droits `paiements.encaisser`, `paiements.annuler` et `paiements.lire`, cloisonnement par
//! établissement, journal. La famille ne lit que les reçus des comptes dont elle est payeuse (`/paiements/mes-recus`).
//! Types : `ent_types::paiements_reglement`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_reglement::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/reglements", get(lister).post(encaisser))
        .route("/paiements/reglements/serie", post(serie))
        .route("/paiements/reglements/{id}/annulation", post(annuler))
        .route("/paiements/reglements/{id}/recus", get(recus_du_reglement))
        .route("/paiements/recus/{id}", get(recu))
        .route("/paiements/mes-recus", get(mes_recus))
}

#[derive(Deserialize)]
struct Filtre {
    foyer_id: Option<Uuid>,
    /// `cheque` (pas encore remis en banque) ou `especes` (pas encore en caisse) : les plus anciens d'abord.
    a_remettre: Option<String>,
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<ReglementListeDto>>> {
    if let Some(moyen) = &f.a_remettre {
        return s
            .ent
            .reglements_a_remettre_for_actor(se.etablissement_id, se.user_id, &se.role, moyen)
            .await
            .map(Json)
            .map_err(map_db);
    }
    s.ent
        .reglements_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn encaisser(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EncaisserBody>,
) -> Res<(StatusCode, Json<EncaissementDto>)> {
    s.ent
        .encaisser_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn serie(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SerieBody>,
) -> Res<(StatusCode, Json<SerieDto>)> {
    s.ent
        .encaisser_serie_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerReglementBody>,
) -> Res<Json<AnnulationDto>> {
    s.ent
        .annuler_reglement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn recus_du_reglement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RecuDto>>> {
    s.ent
        .recus_reglement_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn recu(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RecuDto>> {
    s.ent
        .recu_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_recus(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RecuDto>>> {
    s.ent
        .mes_recus(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}
