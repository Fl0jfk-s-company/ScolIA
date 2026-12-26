//! Routes du registre des accidents d'élèves (socle 34). L'autorité est `ent-db` (`sante_accidents.rs`). Chemins sous
//! `/sante/` : la couche du module santé les ferme tant que le module n'est pas actif.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::sante_accidents::{AccidentVue, SaisieAccident};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sante/accidents", get(lister).post(declarer))
        .route("/sante/accidents/export", get(exporter))
        .route("/sante/accidents/{id}/versions", post(corriger))
}

#[derive(Deserialize)]
struct Periode {
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct Correction {
    version: i32,
    #[serde(default)]
    annule: bool,
    fiche: SaisieAccident,
}

async fn lister(State(st): State<AppState>, s: EntSession, Query(p): Query<Periode>)
    -> Res<impl IntoResponse> {
    let l: Vec<AccidentVue> = st
        .ent
        .sante_accidents_for_actor(s.etablissement_id, s.user_id, &s.role, p.du, p.au)
        .await
        .map_err(map_db)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(l)))
}

async fn declarer(State(st): State<AppState>, s: EntSession, Json(f): Json<SaisieAccident>)
    -> Res<StatusCode> {
    st.ent
        .sante_accident_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, f)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn corriger(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Correction>)
    -> Res<StatusCode> {
    st.ent
        .sante_accident_corriger_for_actor(s.etablissement_id, s.user_id, &s.role, id, c.version, c.fiche, c.annule)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn exporter(State(st): State<AppState>, s: EntSession, Query(p): Query<Periode>)
    -> Res<impl IntoResponse> {
    let x = st
        .ent
        .sante_accidents_export_for_actor(s.etablissement_id, s.user_id, &s.role, p.du, p.au)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", x.nom_fichier)),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        x.contenu,
    ))
}
