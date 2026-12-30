//! Routes du socle 4, lot A8 « fiche de rentrée » (ADM-63 à ADM-65) et INS-38.
//!
//! * Secrétariat (`fiche_rentree.gerer`, traitement : `dossier_admin.propositions.traiter`) : campagnes
//!   (`/fiche-rentree/campagnes`), file et détail des fiches, traitement, dispense.
//! * Famille (compte parent, ses propres fiches seulement : une fiche d'un autre est introuvable) :
//!   `/fiche-rentree/mes-fiches`, réponse par section, envoi.
//!
//! L'établissement et l'acteur viennent de la session, jamais du corps ; l'heure est celle du serveur. Les réponses
//! portent des noms de titulaires et des remarques de familles : jamais gardées dans un cache. **Aucune route sans session.**

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::fiche_rentree::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/fiche-rentree/campagnes", get(campagnes).post(ouvrir))
        .route("/fiche-rentree/campagnes/{id}/clore", post(clore))
        .route("/fiche-rentree/campagnes/{id}/fiches", get(file))
        .route("/fiche-rentree/fiches/{id}", get(detail))
        .route("/fiche-rentree/fiches/{id}/traiter", post(traiter))
        .route("/fiche-rentree/fiches/{id}/dispenser", post(dispenser))
        .route("/fiche-rentree/mes-fiches", get(mes_fiches))
        .route(
            "/fiche-rentree/mes-fiches/{id}/sections/{section}",
            put(repondre),
        )
        .route("/fiche-rentree/mes-fiches/{id}/envoyer", post(envoyer))
}

/// Noms de titulaires et remarques des familles : jamais gardés dans un cache de navigateur ou de mandataire.
fn sans_cache<T: serde::Serialize>(j: T) -> axum::response::Response {
    let mut r = Json(j).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CampagneFicheSaisieDto>,
) -> Res<(StatusCode, axum::response::Response)> {
    let c = s
        .ent
        .ouvrir_campagne_fiche_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, sans_cache(c)))
}

async fn campagnes(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let c = s
        .ent
        .campagnes_fiche_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(c))
}

async fn clore(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let c = s
        .ent
        .clore_campagne_fiche_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(c))
}

#[derive(Debug, Deserialize)]
struct FiltreFile {
    #[serde(default)]
    etat: Option<String>,
}

async fn file(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<FiltreFile>,
) -> Res<axum::response::Response> {
    let l = s
        .ent
        .file_fiches_rentree_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.etat.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn detail(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let f = s
        .ent
        .fiche_rentree_secretariat_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(f))
}

async fn traiter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .traiter_fiche_rentree_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn dispenser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .dispenser_fiche_rentree_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mes_fiches(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let l = s
        .ent
        .mes_fiches_rentree_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn repondre(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, section)): Path<(Uuid, String)>,
    Json(b): Json<ReponseSectionDto>,
) -> Res<axum::response::Response> {
    let f = s
        .ent
        .repondre_section_fiche_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &section,
            &b,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(f))
}

async fn envoyer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let f = s
        .ent
        .envoyer_fiche_rentree_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(f))
}
