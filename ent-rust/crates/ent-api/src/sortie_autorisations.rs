//! Autorisations permanentes de sortie côté vie scolaire : liste à revoir, fiche d'un élève, saisie.
//! Les droits sont décidés par `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{NaiveDate, NaiveTime};
use ent_types::sorties::{
    AutorisationARevoirDto, AutorisationFicheDto, EnregistrerAutorisationBody, PermanenceListeDto,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/vs/sorties/autorisations/a-revoir", get(a_revoir))
        .route(
            "/vs/sorties/autorisations/{eleve_id}",
            get(fiche).put(enregistrer),
        )
        .route("/vs/permanence/attendus", get(permanence))
}

async fn a_revoir(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<AutorisationARevoirDto>>> {
    state
        .ent
        .autorisations_a_revoir_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fiche(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<AutorisationFicheDto>> {
    state
        .ent
        .autorisation_fiche_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn enregistrer(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
    Json(body): Json<EnregistrerAutorisationBody>,
) -> Res<StatusCode> {
    state
        .ent
        .enregistrer_autorisation_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
            body,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct Heure {
    jour: NaiveDate,
    debut: NaiveTime,
    fin: NaiveTime,
}

async fn permanence(
    State(state): State<AppState>,
    session: EntSession,
    Query(h): Query<Heure>,
) -> Res<Json<PermanenceListeDto>> {
    state
        .ent
        .permanence_attendus_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            h.jour,
            h.debut,
            h.fin,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
