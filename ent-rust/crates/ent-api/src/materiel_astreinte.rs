//! Routes `/materiel/*` de l'astreinte technique (socle 44).
//!
//! Aucune règle ici : droits, horaires, délais et cloisonnement sont dans `ent-db/src/materiel_astreinte.rs`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::materiel_astreinte::{
    AgentChoix, AppelVue, Consignes, DemandeProche, Reglages, SemaineSaisie, SemaineVue,
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/materiel/astreintes",
            get(astreintes).post(astreinte_declarer),
        )
        .route(
            "/materiel/astreintes/reglages",
            get(reglages).post(reglages_definir),
        )
        .route("/materiel/astreintes/agents", get(agents))
        .route("/materiel/astreintes/consignes", get(consignes))
        .route("/materiel/astreintes/appels", get(appels))
        .route("/materiel/astreintes/{id}/annuler", post(astreinte_annuler))
        .route("/materiel/interventions/similaires", get(similaires))
        .route("/materiel/interventions/{id}/accuser", post(accuser))
}

#[derive(Debug, Deserialize)]
struct FiltreLieu {
    lieu: String,
}

async fn reglages(State(s): State<AppState>, session: EntSession) -> Res<Json<Reglages>> {
    Ok(Json(
        s.ent
            .materiel_astreinte_reglages(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn reglages_definir(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<Reglages>,
) -> Res<Json<Reglages>> {
    Ok(Json(
        s.ent
            .materiel_astreinte_reglages_definir(&acteur(&session), b)
            .await
            .map_err(map_db)?,
    ))
}

async fn astreintes(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<SemaineVue>>> {
    Ok(Json(
        s.ent
            .materiel_astreintes(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn astreinte_declarer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SemaineSaisie>,
) -> Res<(StatusCode, Json<SemaineVue>)> {
    let v = s
        .ent
        .materiel_astreinte_declarer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn astreinte_annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<serde_json::Value>> {
    s.ent
        .materiel_astreinte_annuler(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({})))
}

async fn agents(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<AgentChoix>>> {
    Ok(Json(
        s.ent
            .materiel_astreinte_agents(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn consignes(State(s): State<AppState>, session: EntSession) -> Res<Json<Consignes>> {
    Ok(Json(
        s.ent
            .materiel_astreinte_consignes(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn appels(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<AppelVue>>> {
    Ok(Json(
        s.ent
            .materiel_astreinte_appels(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn similaires(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreLieu>,
) -> Res<Json<Vec<DemandeProche>>> {
    Ok(Json(
        s.ent
            .materiel_demandes_proches(&acteur(&session), &f.lieu)
            .await
            .map_err(map_db)?,
    ))
}

async fn accuser(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<serde_json::Value>> {
    s.ent
        .materiel_astreinte_accuser(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(Json(json!({})))
}
