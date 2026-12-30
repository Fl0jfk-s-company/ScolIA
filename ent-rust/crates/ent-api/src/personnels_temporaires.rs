//! Routes des visites d'une journée et des accès de secours (socle 6, lot P10, PRS-120 et PRS-125).
//! Préfixes `/personnels/visites`, `/visites` (le visiteur) et `/personnels/acces/{user}/secours`. L'autorité est `ent-db`
//! (`personnels_temporaires.rs`, `comptes_securite.rs`) : droit `acces.temporaire`, hiérarchie, cloisonnement, journal.

use axum::extract::{Path, State};
use axum::http::{header, HeaderName, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::personnels_temporaires::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{map_compte_sensible, map_db};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/personnels/visites", get(lister).post(ouvrir))
        .route("/personnels/visites/{id}/prolongation", post(prolonger))
        .route("/personnels/visites/{id}/cloture", post(clore))
        .route("/personnels/visites/{id}/lectures", get(journal))
        .route("/visites", get(miennes))
        .route("/visites/{id}/cours/{cours}/{lecture}", get(lire))
        .route("/personnels/acces-secours", get(secours_ouverts))
        .route(
            "/personnels/acces/{user_id}/secours",
            get(secours_etat).post(secours_ouvrir).delete(secours_clore),
        )
}

async fn lister(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<VisiteDto>>> {
    s.ent
        .visites_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<OuvrirVisiteBody>,
) -> Res<(StatusCode, Json<VisiteDto>)> {
    let v = s
        .ent
        .visite_ouvrir_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn prolonger(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<VisiteDto>> {
    s.ent
        .visite_prolonger_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn clore(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<VisiteDto>> {
    s.ent
        .visite_revoquer_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn journal(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<VisiteLectureDto>>> {
    s.ent
        .visite_journal_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn miennes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<VisiteDto>>> {
    s.ent
        .mes_visites(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lire(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, cours, lecture)): Path<(Uuid, Uuid, String)>,
) -> Res<([(HeaderName, &'static str); 1], Json<ContenuVisiteDto>)> {
    let c = s
        .ent
        .visite_lire(se.etablissement_id, se.user_id, id, cours, &lecture)
        .await
        .map_err(map_db)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(c)))
}

async fn secours_ouverts(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<SecoursOuvertLigneDto>>> {
    s.ent
        .secours_ouverts_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn secours_etat(
    State(s): State<AppState>,
    se: EntSession,
    Path(cible): Path<Uuid>,
) -> Res<Json<SecoursEtatDto>> {
    s.ent
        .secours_etat_for_actor(se.etablissement_id, se.user_id, &se.role, cible)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn secours_ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(cible): Path<Uuid>,
    Json(b): Json<OuvrirSecoursBody>,
) -> Res<(
    StatusCode,
    [(HeaderName, &'static str); 1],
    Json<SecoursOuvertDto>,
)> {
    let o = s
        .ent
        .secours_ouvrir_for_actor(se.etablissement_id, se.user_id, &se.role, cible, &b)
        .await
        .map_err(|e| map_compte_sensible(&e).unwrap_or_else(|| map_db(e)))?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(o),
    ))
}

async fn secours_clore(
    State(s): State<AppState>,
    se: EntSession,
    Path(cible): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .secours_clore_for_actor(se.etablissement_id, se.user_id, &se.role, cible)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
