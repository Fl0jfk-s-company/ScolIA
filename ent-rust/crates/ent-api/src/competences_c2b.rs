//! Socle 22, lot C2 : compétences portées par une évaluation (colonnes à côté de la note). L'autorité est `ent-db`.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::competences_c2b::{ChoisirElements, GrilleCompetences, SaisirColonnes};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/competences/evaluations/{id}", get(grille))
        .route("/competences/evaluations/{id}/elements", put(elements))
        .route(
            "/competences/evaluations/{id}/positionnements",
            post(saisir),
        )
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

async fn jour(st: &AppState, s: &EntSession) -> Res<chrono::NaiveDate> {
    st.ent
        .aujourdhui_etablissement(s.etablissement_id)
        .await
        .map_err(map_db)
}

async fn grille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<GrilleCompetences>> {
    let j = jour(&st, &s).await?;
    st.ent
        .competences_grille_for_actor(s.etablissement_id, s.user_id, &s.role, j, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn elements(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ChoisirElements>,
) -> Res<Json<GrilleCompetences>> {
    let j = jour(&st, &s).await?;
    st.ent
        .competences_grille_elements_for_actor(s.etablissement_id, s.user_id, &s.role, j, id, c)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn saisir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<SaisirColonnes>,
) -> Res<Json<GrilleCompetences>> {
    let j = jour(&st, &s).await?;
    st.ent
        .competences_grille_saisir_for_actor(s.etablissement_id, s.user_id, &s.role, j, id, c)
        .await
        .map(Json)
        .map_err(map_db)
}
