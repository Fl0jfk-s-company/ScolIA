//! `/specialites` : découverte des spécialités (campagnes, créneaux, choix des élèves). Les droits sont jugés par le
//! service (`ent-db/specialites.rs`).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_types::specialites::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

#[derive(serde::Deserialize)]
struct Forcer {
    #[serde(default)]
    forcer: bool,
}

async fn lire(State(s): State<AppState>, se: EntSession) -> Res<Json<EcranSpeDto>> {
    Ok(Json(
        s.ent
            .specialites_for_actor(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn campagne_creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CampagneSpeBody>,
) -> Res<StatusCode> {
    s.ent
        .enregistrer_campagne_spe_for_actor(se.etablissement_id, &se.role, None, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn campagne_modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CampagneSpeBody>,
) -> Res<StatusCode> {
    s.ent
        .enregistrer_campagne_spe_for_actor(se.etablissement_id, &se.role, Some(id), &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn creneaux_ajouter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CreneauxSpeBody>,
) -> Res<StatusCode> {
    s.ent
        .ajouter_creneaux_spe_for_actor(se.etablissement_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn creneau_supprimer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Forcer>,
) -> Res<StatusCode> {
    s.ent
        .supprimer_creneau_spe_for_actor(se.etablissement_id, se.user_id, &se.role, id, q.forcer)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn choisir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ChoixSpeBody>,
) -> Res<StatusCode> {
    s.ent
        .choisir_creneau_spe_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ChoixSpeBody>,
) -> Res<StatusCode> {
    s.ent
        .retirer_choix_spe_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ValidationSpeBody>,
) -> Res<StatusCode> {
    s.ent
        .valider_choix_spe_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/specialites", get(lire))
        .route("/specialites/campagnes", post(campagne_creer))
        .route("/specialites/campagnes/{id}", put(campagne_modifier))
        .route(
            "/specialites/campagnes/{id}/creneaux",
            post(creneaux_ajouter),
        )
        .route("/specialites/campagnes/{id}/validation", post(valider))
        .route("/specialites/creneaux/{id}", delete(creneau_supprimer))
        .route("/specialites/choix", post(choisir))
        .route("/specialites/choix/retrait", post(retirer))
}
