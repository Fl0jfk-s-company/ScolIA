//! Routes du socle 14, lot AC5 : registre de sécurité, comptes rendus d'exercice, rappels. Droits vérifiés par `ent-db`.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::accueil_securite::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/accueil/securite/registre", get(registre))
        .route("/accueil/securite/exercices", get(exercices).post(planifier))
        .route("/accueil/securite/exercices/{id}/prealables", post(prealables))
        .route("/accueil/securite/exercices/{id}/lancer", post(lancer))
        .route("/accueil/securite/exercices/{id}/annuler", post(annuler))
        .route("/accueil/securite/exercices/{id}/familles", post(familles))
        .route("/accueil/securite/exercices/{id}/constats", post(constat))
        .route("/accueil/securite/exercices/{id}/transmission", post(transmettre))
        .route("/accueil/securite/comptes-rendus/{alerte}", get(lire).post(enregistrer))
        .route("/accueil/securite/comptes-rendus/{alerte}/valider", post(valider))
        .route("/accueil/securite/actions/{id}/faite", post(action_faite))
        .route("/accueil/securite/reglages", post(regler))
}

/// Noms (rédacteur, validateur, responsables) : jamais en cache.
fn sans_cache<T: serde::Serialize>(j: T) -> axum::response::Response {
    let mut r = Json(j).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn registre(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let r = s
        .ent
        .registre_securite_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(alerte): Path<Uuid>,
) -> Res<axum::response::Response> {
    let r = s
        .ent
        .compte_rendu_alerte_a(se.etablissement_id, se.user_id, &se.role, alerte, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn enregistrer(
    State(s): State<AppState>,
    se: EntSession,
    Path(alerte): Path<Uuid>,
    Json(b): Json<CompteRenduSaisieDto>,
) -> Res<axum::response::Response> {
    let r = s
        .ent
        .enregistrer_compte_rendu_a(se.etablissement_id, se.user_id, &se.role, alerte, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(alerte): Path<Uuid>,
) -> Res<axum::response::Response> {
    let r = s
        .ent
        .valider_compte_rendu_a(se.etablissement_id, se.user_id, &se.role, alerte, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn action_faite(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .marquer_action_securite_faite_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<FrequenceSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .regler_frequence_exercice_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn exercices(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let r = s
        .ent
        .exercices_surete_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn planifier(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ExerciceSaisieDto>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = s
        .ent
        .exercice_surete_planifier_a(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn prealables(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PrealablesDto>,
) -> Res<StatusCode> {
    s.ent
        .exercice_surete_prealables_a(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn lancer(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .exercice_surete_lancer_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn annuler(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .exercice_surete_annuler_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn familles(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TexteExerciceDto>,
) -> Res<StatusCode> {
    s.ent
        .exercice_surete_familles_a(se.etablissement_id, se.user_id, &se.role, id, &b.texte, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn constat(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TexteExerciceDto>,
) -> Res<StatusCode> {
    s.ent
        .exercice_surete_constat_a(se.etablissement_id, se.user_id, &se.role, id, &b.texte)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn transmettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TexteExerciceDto>,
) -> Res<StatusCode> {
    s.ent
        .exercice_surete_transmettre_a(se.etablissement_id, se.user_id, &se.role, id, &b.texte, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
