//! Routes de la revue des accès du personnel et du tableau de qualité (socle 6, lot P10).
//! Préfixes `/personnels/revues-acces` et `/personnels/qualite`. L'autorité est `ent-db` (`personnels_revue.rs`) :
//! droit `acces.revue`, cloisonnement par établissement, journal. Types : `ent_types::personnels_revue`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::personnels_revue::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/personnels/revues-acces", get(lister).post(ouvrir))
        .route("/personnels/revues-acces/{id}", get(detail))
        .route(
            "/personnels/revues-acces/{id}/lignes/{ligne}/decision",
            post(decider),
        )
        .route("/personnels/revues-acces/{id}/cloture", post(clore))
        .route("/personnels/qualite", get(qualite))
}

async fn lister(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<RevueAccesResumeDto>>> {
    state
        .ent
        .revues_acces_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ouvrir(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<(StatusCode, Json<RevueAccesDto>)> {
    state
        .ent
        .ouvrir_revue_acces_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(|r| (StatusCode::CREATED, Json(r)))
        .map_err(map_db)
}

async fn detail(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RevueAccesDto>> {
    state
        .ent
        .revue_acces_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decider(
    State(state): State<AppState>,
    session: EntSession,
    Path((id, ligne)): Path<(Uuid, Uuid)>,
    Json(b): Json<DeciderLigneBody>,
) -> Res<Json<RevueAccesDto>> {
    state
        .ent
        .decider_ligne_revue_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            ligne,
            &b,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn clore(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RevueAccesDto>> {
    state
        .ent
        .clore_revue_acces_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn qualite(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<QualitePersonnelsDto>> {
    state
        .ent
        .qualite_personnels_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}
