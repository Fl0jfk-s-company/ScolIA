//! Socle 50 (premier degré) : liste de classe de l'ATSEM et photos de classe. L'autorité est `ent-db`
//! (`ecole_l35.rs`).

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use ent_types::ecole::{ClasseAtsemDto, ElevePhotoClasseDto, PhotoClasseDto, PhotoClasseSaisieDto};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub(crate) fn routes(limite_photo: DefaultBodyLimit) -> Router<AppState> {
    Router::new()
        .route("/ecoles/atsem/classes", get(classes_atsem))
        .route("/ecoles/classes/{classe}/photos/eleves", get(eleves_photo))
        .route(
            "/ecoles/classes/{classe}/photos",
            get(photos_classe).post(publier).layer(limite_photo),
        )
        .route("/ecoles/famille/photos/{eleve}", get(photos_famille))
        .route("/ecoles/photos/{photo}/contenu", get(contenu))
        .route("/ecoles/photos/{photo}/retirer", post(retirer))
}

async fn classes_atsem(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ClasseAtsemDto>>> {
    s.ent
        .ecole_atsem_classes_for_actor(session.etablissement_id, &session.role, session.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn eleves_photo(
    State(s): State<AppState>,
    session: EntSession,
    Path(classe): Path<Uuid>,
) -> Res<Json<Vec<ElevePhotoClasseDto>>> {
    s.ent
        .ecole_photo_eleves_for_actor(
            session.etablissement_id,
            &session.role,
            session.user_id,
            classe,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn photos_classe(
    State(s): State<AppState>,
    session: EntSession,
    Path(classe): Path<Uuid>,
) -> Res<Json<Vec<PhotoClasseDto>>> {
    s.ent
        .ecole_photos_classe_for_actor(
            session.etablissement_id,
            &session.role,
            session.user_id,
            classe,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn publier(
    State(s): State<AppState>,
    session: EntSession,
    Path(classe): Path<Uuid>,
    Json(b): Json<PhotoClasseSaisieDto>,
) -> Res<(StatusCode, Json<PhotoClasseDto>)> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let photo = s
        .ent
        .ecole_photo_publier_for_actor(
            session.etablissement_id,
            &session.role,
            session.user_id,
            classe,
            ent_db::PhotoClasseSaisie {
                legende: b.legende,
                content_type: b.mime_type,
                octets,
                eleves: b.eleves,
                attestation: b.attestation,
            },
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(photo)))
}

async fn photos_famille(
    State(s): State<AppState>,
    session: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<PhotoClasseDto>>> {
    s.ent
        .ecole_photos_famille_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct PourEnfant {
    /// Présent : lecture par la famille de cet enfant.
    eleve: Option<Uuid>,
}

async fn contenu(
    State(s): State<AppState>,
    session: EntSession,
    Path(photo): Path<Uuid>,
    Query(q): Query<PourEnfant>,
) -> Res<impl IntoResponse> {
    let (mime, octets) = s
        .ent
        .ecole_photo_contenu_for_actor(
            session.etablissement_id,
            &session.role,
            session.user_id,
            photo,
            q.eleve,
        )
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        ],
        octets,
    ))
}

async fn retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(photo): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .ecole_photo_retirer_for_actor(
            session.etablissement_id,
            &session.role,
            session.user_id,
            photo,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
