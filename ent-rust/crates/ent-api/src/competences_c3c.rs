//! Routes du lot C3c du socle 22 (compétences) : projets du bilan périodique (EPI, AP, parcours).
//!
//! L'autorité est `ent-db` (`competences_c3c.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::competences_c3c::{ApprecierProjet, DeclarerProjet, ProjetEleveVue, ProjetVue, RattachementVue, RattacherEleve};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/competences/projets", post(declarer).get(annee))
        .route("/competences/projets/{id}/cloture", post(clore))
        .route("/competences/projets/eleves", post(rattacher))
        .route("/competences/projets/appreciations", post(apprecier))
        .route("/competences/eleves/{id}/projets", get(eleve))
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
struct Annee {
    annee_id: Uuid,
}

#[derive(Deserialize)]
struct Cloture {
    au: NaiveDate,
}

async fn declarer(State(st): State<AppState>, s: EntSession, Json(c): Json<DeclarerProjet>) -> Res<Json<ProjetVue>> {
    json(st.ent.competences_projet_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, c).await)
}

async fn annee(State(st): State<AppState>, s: EntSession, Query(a): Query<Annee>) -> Res<Json<Vec<ProjetVue>>> {
    json(st.ent.competences_projets_annee_for_actor(s.etablissement_id, &s.role, a.annee_id).await)
}

async fn clore(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Cloture>) -> Res<Json<ProjetVue>> {
    json(st.ent.competences_projet_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id, c.au).await)
}

async fn rattacher(State(st): State<AppState>, s: EntSession, Json(c): Json<RattacherEleve>) -> Res<Json<RattachementVue>> {
    json(st.ent.competences_projet_rattacher_for_actor(s.etablissement_id, s.user_id, &s.role, c).await)
}

async fn apprecier(State(st): State<AppState>, s: EntSession, Json(c): Json<ApprecierProjet>) -> Res<Json<()>> {
    json(st.ent.competences_projet_apprecier_for_actor(s.etablissement_id, s.user_id, &s.role, c).await)
}

async fn eleve(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ProjetEleveVue>>> {
    json(st.ent.competences_projets_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}
