//! Routes `/comptabilite/reglementation/*` du socle 48, lot CG19 : paramètres réglementaires datés et notes de version.
//! Aucune règle ici : droits `comptabilite.*`, ajout seul et dates sont dans `ent-db` (`comptabilite_reglementaire.rs`).

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::comptabilite_reglementaire::*;
use serde::Deserialize;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/comptabilite/reglementation/parametres",
            get(parametres).post(fixer),
        )
        .route(
            "/comptabilite/reglementation/parametres/historique",
            get(historique),
        )
        .route(
            "/comptabilite/reglementation/initialiser",
            post(initialiser),
        )
        .route(
            "/comptabilite/reglementation/notes",
            get(notes).post(publier_note),
        )
}

#[derive(Deserialize)]
struct FiltreDate {
    date: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct FiltreCle {
    cle: String,
}

async fn parametres(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDate>,
) -> Res<Json<Vec<ParametreDto>>> {
    let date = f.date.unwrap_or_else(|| Utc::now().date_naive());
    Ok(Json(
        st.ent
            .cg_parametres_a(s.etablissement_id, s.user_id, &s.role, date)
            .await
            .map_err(map_db)?,
    ))
}

async fn historique(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreCle>,
) -> Res<Json<Vec<VersionParametreDto>>> {
    Ok(Json(
        st.ent
            .cg_parametre_historique_a(s.etablissement_id, s.user_id, &s.role, &f.cle)
            .await
            .map_err(map_db)?,
    ))
}

async fn fixer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<FixerParametreBody>,
) -> Res<(StatusCode, Json<ParametreDto>)> {
    let p = st
        .ent
        .cg_parametre_fixer_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(p)))
}

async fn initialiser(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<InitialisationReglementaireDto>> {
    Ok(Json(
        st.ent
            .cg_reglementation_initialiser_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn notes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<NoteVersionDto>>> {
    Ok(Json(
        st.ent
            .cg_notes_version_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn publier_note(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PublierNoteBody>,
) -> Res<(StatusCode, Json<NoteVersionDto>)> {
    let n = st
        .ent
        .cg_publier_note_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(n)))
}
