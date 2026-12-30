//! Routes du socle 4, lot A11 (« qui recevra », « appeler la famille ») et lot A10 (import d'identifiants par
//! fichier). L'établissement et l'acteur viennent de la session ; les droits sont vérifiés dans `ent-db`. Les
//! réponses portent des coordonnées : jamais gardées dans un cache. **Aucune route sans session.**

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::dossier_destinataires::ImportIdentifiantsBody;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res = Result<Response, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/dossier/eleves/{id}/destinataires", get(destinataires))
        .route("/dossier/eleves/{id}/joignables", get(joignables))
        .route("/dossier/identifiants/import/apercu", post(apercu_import))
        .route("/dossier/identifiants/import", post(appliquer_import))
}

fn sans_cache<T: serde::Serialize>(j: T) -> Response {
    let mut r = Json(j).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

#[derive(Deserialize)]
struct Nature {
    nature: Option<String>,
}

#[derive(Deserialize)]
struct Motif {
    motif: Option<String>,
}

async fn destinataires(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Nature>,
) -> Res {
    let r = s
        .ent
        .apercu_responsables_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.nature.as_deref().unwrap_or("information"),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn joignables(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Motif>,
) -> Res {
    let r = s
        .ent
        .joignables_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            q.motif.as_deref().unwrap_or("urgence"),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn apercu_import(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ImportIdentifiantsBody>,
) -> Res {
    let r = s
        .ent
        .apercu_import_identifiants_for_actor(se.etablissement_id, se.user_id, &se.role, &b.contenu)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn appliquer_import(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ImportIdentifiantsBody>,
) -> Res {
    let Some(empreinte) = b.empreinte.as_deref() else {
        return Err((
            StatusCode::BAD_REQUEST,
            "relire l'aperçu avant d'appliquer".to_string(),
        ));
    };
    let r = s
        .ent
        .appliquer_import_identifiants_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.contenu,
            empreinte,
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}
