//! Routes du lot C2 du socle 22 (compétences) : positionnements historisés.
//!
//! L'autorité est `ent-db` (`competences_c2.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en
//! cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::competences_c2::{Positionner, PositionnementVue, VersionPositionnement};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/competences/positionnements", post(positionner))
        .route("/competences/positionnements/{id}/annulation", post(annuler))
        .route("/competences/positionnements/{id}/correction", post(corriger))
        .route("/competences/positionnements/{id}/historique", get(historique))
        .route("/competences/eleves/{id}/positionnements", get(de_l_eleve))
        .route("/competences/eleves/{id}/apercu-famille", get(apercu_famille))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

#[derive(Deserialize)]
struct AnnulerBody {
    motif: String,
}

#[derive(Deserialize)]
struct FiltreElement {
    element_id: Option<Uuid>,
}

async fn positionner(State(st): State<AppState>, s: EntSession, Json(c): Json<Positionner>) -> Res<Json<PositionnementVue>> {
    json(st.ent.competences_positionner_for_actor(s.etablissement_id, s.user_id, &s.role, c).await)
}

async fn annuler(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<AnnulerBody>) -> Res<Json<PositionnementVue>> {
    json(st.ent.competences_positionnement_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.motif).await)
}

#[derive(Deserialize)]
struct CorrectionBody {
    statut: String,
    #[serde(default)]
    niveau: Option<String>,
    motif: String,
}

async fn corriger(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<CorrectionBody>) -> Res<Json<PositionnementVue>> {
    json(st.ent.competences_positionnement_corriger_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.statut, b.niveau.as_deref(), &b.motif).await)
}

async fn historique(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<VersionPositionnement>>> {
    json(st.ent.competences_positionnement_historique_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn apercu_famille(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<PositionnementVue>>> {
    json(st.ent.competences_apercu_famille_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn de_l_eleve(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Query(f): Query<FiltreElement>) -> Res<Json<Vec<PositionnementVue>>> {
    json(st.ent.competences_positionnements_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id, f.element_id).await)
}
