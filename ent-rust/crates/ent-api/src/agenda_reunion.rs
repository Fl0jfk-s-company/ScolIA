//! Routes `/agenda/reunions*` (socle 19, lot AG7). L'autorité est `ent-db::agenda_reunion` : ces routes
//! ne font que traduire HTTP ↔ service.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::agenda_reunion::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/agenda/reunions", get(liste).post(creer))
        .route("/agenda/reunions/{id}", get(lire))
        .route("/agenda/reunions/{id}/ordre-du-jour", put(ordre_du_jour))
        .route("/agenda/reunions/{id}/convoquer", post(convoquer))
        .route("/agenda/reunions/{id}/emarger", post(emarger))
        .route("/agenda/reunions/{id}/relancer", post(relancer))
        .route("/agenda/reunion-delais", get(delais).put(regler_delai))
        .route("/agenda/reunions/{id}/presences", put(presences))
        .route("/agenda/reunions/{id}/compte-rendu", put(compte_rendu))
        .route(
            "/agenda/reunions/{id}/compte-rendu/diffuser",
            post(diffuser),
        )
        .route("/agenda/reunions/{id}/suites", post(suite_ajouter))
        .route("/agenda/reunion-suites/{id}", post(suite_marquer))
}

async fn liste(State(s): State<AppState>, se: EntSession) -> Res<ListeReunions> {
    s.ent
        .reunions_miennes(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelleReunion>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_creer(se.etablissement_id, se.user_id, &se.role, n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_relancer(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn delais(State(s): State<AppState>, se: EntSession) -> Res<Vec<DelaiReunion>> {
    s.ent
        .reunion_delais(se.etablissement_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler_delai(
    State(s): State<AppState>,
    se: EntSession,
    Json(d): Json<DelaiReunion>,
) -> Res<Vec<DelaiReunion>> {
    s.ent
        .reunion_delai_regler(se.etablissement_id, se.user_id, &se.role, d)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_lire(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ordre_du_jour(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<OrdreDuJour>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_ordre_du_jour(se.etablissement_id, se.user_id, &se.role, id, o)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn convoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DemandeConvocation>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_convoquer(se.etablissement_id, se.user_id, &se.role, id, d)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn emarger(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_emarger(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn presences(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<SaisiePresences>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_presences(se.etablissement_id, se.user_id, &se.role, id, p)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn compte_rendu(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<SaisieCompteRendu>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_compte_rendu(se.etablissement_id, se.user_id, &se.role, id, c)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn diffuser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DiffusionCompteRendu>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_diffuser(se.etablissement_id, se.user_id, &se.role, id, d)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn suite_ajouter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleSuite>,
) -> Res<ReunionDetail> {
    s.ent
        .reunion_suite_ajouter(se.etablissement_id, se.user_id, &se.role, id, n)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn suite_marquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MarquerSuite>,
) -> Res<bool> {
    s.ent
        .reunion_suite_marquer(se.etablissement_id, se.user_id, id, m.faite)
        .await
        .map(|()| Json(m.faite))
        .map_err(map_db)
}
