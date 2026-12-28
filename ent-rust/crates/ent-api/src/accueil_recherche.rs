//! Routes de la procédure « élève introuvable » (socle 14). L'établissement et l'acteur viennent de la session ; l'heure
//! est celle du serveur. Aucun envoi : les alertes sont simulées.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::recherche_eleve::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/accueil/recherches", get(lister).post(ouvrir))
        .route("/accueil/recherches/{id}", get(detail))
        .route("/accueil/recherches/{id}/etapes", post(noter))
        .route("/accueil/recherches/{id}/cloture", post(clore))
}

/// Données d'élève et téléphones : jamais en cache.
fn sans_cache<T: serde::Serialize>(j: T) -> Response {
    let mut r = Json(j).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn lister(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let l = s
        .ent
        .recherches_eleves(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RechercheOuvertureDto>,
) -> Res<(StatusCode, Response)> {
    let d = s
        .ent
        .ouvrir_recherche_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, sans_cache(d)))
}

async fn detail(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let d = s
        .ent
        .recherche_detail(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(d))
}

async fn noter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EtapeSaisieDto>,
) -> Res<Response> {
    let d = s
        .ent
        .noter_etape_recherche_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(d))
}

async fn clore(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ClotureRechercheDto>,
) -> Res<Response> {
    let d = s
        .ent
        .clore_recherche_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(d))
}
