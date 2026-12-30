//! Routes `/materiel/conventions*` et `/materiel/preventif*` du socle 44, lot RM9. Aucune règle ici : droits et
//! cloisonnement sont dans `ent-db`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::materiel_conventions::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/materiel/conventions", get(tableau).post(creer))
        .route("/materiel/conventions/reglage", post(regler))
        .route("/materiel/conventions/{id}/creneaux", post(creneau))
        .route("/materiel/conventions/{id}/signature", post(signer))
        .route("/materiel/conventions/{id}/reservations", post(reserver))
        .route("/materiel/conventions/{id}/ponctuelle", post(ponctuelle))
        .route("/materiel/conventions/{id}/resiliation", post(resilier))
        .route("/materiel/preventif", get(preventif).post(preventif_creer))
        .route("/materiel/preventif/{id}", post(preventif_modifier))
}

async fn tableau(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<ConventionsTableauDto>> {
    Ok(Json(
        s.ent
            .conventions_tableau(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ConventionSaisieDto>,
) -> Res<(StatusCode, Json<ConventionDto>)> {
    let v = s
        .ent
        .convention_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn regler(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ConventionsReglageDto>,
) -> Res<StatusCode> {
    s.ent
        .conventions_regler(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn creneau(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConventionCreneauSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .convention_creneau_ajouter(&acteur(&session), id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn signer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConventionVersionDto>,
) -> Res<Json<ConventionRapportDto>> {
    Ok(Json(
        s.ent
            .convention_signer(&acteur(&session), id, b.version)
            .await
            .map_err(map_db)?,
    ))
}

async fn reserver(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ConventionRapportDto>> {
    Ok(Json(
        s.ent
            .convention_reserver(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn ponctuelle(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConventionPonctuelleDto>,
) -> Res<StatusCode> {
    s.ent
        .convention_reserver_ponctuel(&acteur(&session), id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn resilier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConventionVersionDto>,
) -> Res<StatusCode> {
    s.ent
        .convention_resilier(&acteur(&session), id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn preventif(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<PreventifTableauDto>> {
    Ok(Json(
        s.ent
            .preventif_tableau(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn preventif_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<PreventifSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .preventif_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn preventif_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PreventifModifDto>,
) -> Res<StatusCode> {
    s.ent
        .preventif_modifier(&acteur(&session), id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
