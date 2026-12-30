//! Socle 17, compléments : informations du jour, budget d'attention, apparitions d'un enfant sur les images,
//! personnels sans compte, cibles de personnels et affiche. Tout est jugé par `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use ent_db::publications_jour::{Apparition, CiblePersonnels, InformationsDuJour, TableauBudget};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/publications/jour", get(jour))
        .route("/publications/budget", get(tableau))
        .route("/publications/apparitions", get(apparitions))
        .route("/publications/personnels-sans-compte", get(sans_compte))
        .route("/publications/cibles-personnels", get(cibles))
        .route("/publications/{id}/affiche.pdf", get(affiche))
}

#[derive(Deserialize)]
struct JourQuery {
    #[serde(default)]
    eleve_id: Option<Uuid>,
}

async fn jour(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<InformationsDuJour>> {
    s.ent
        .pub_informations_du_jour_for_actor(se.etablissement_id, se.user_id, &se.role, q.eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn tableau(State(s): State<AppState>, se: EntSession) -> Res<Json<TableauBudget>> {
    s.ent
        .pub_tableau_budget_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn apparitions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<Apparition>>> {
    s.ent
        .pub_apparitions_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn sans_compte(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<String>>> {
    s.ent
        .pub_personnels_sans_compte_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn cibles(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<CiblePersonnels>>> {
    s.ent
        .pub_cibles_personnels_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn affiche(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let pdf = s
        .ent
        .pub_affiche_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    let mut r = axum::response::Response::new(axum::body::Body::from(pdf));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"affiche.pdf\""),
    );
    Ok(r)
}
