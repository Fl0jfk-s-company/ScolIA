//! Routes du lot IN7b du socle 35 (inclusion) : tutorat (INC-154 à INC-156).
//!
//! L'autorité est `ent-db` (`inclusion_in7b.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_in7b::{
    DesignerTuteur, MonTutorat, MonTutore, NouvelleRencontre, RencontreVue, TutoratVue,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/tutorats", get(tutorats).post(designer))
        .route(
            "/inclusion/tutorats/{id}/rencontres",
            get(rencontres).post(noter),
        )
        .route("/inclusion/tutorats/{id}/cloture", post(clore))
        .route("/inclusion/mes-tutores", get(mes_tutores))
        .route("/inclusion/mon-tutorat", get(mon_tutorat))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct FiltreEleve {
    eleve: Uuid,
}

async fn designer(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<DesignerTuteur>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_tutorat_designer_for_actor(s.etablissement_id, s.user_id, &s.role, d)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn tutorats(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<TutoratVue>>> {
    json(
        st.ent
            .inclusion_tutorats_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
            .await,
    )
}

async fn noter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleRencontre>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_tutorat_rencontre_noter_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn rencontres(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RencontreVue>>> {
    json(
        st.ent
            .inclusion_tutorat_rencontres_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn clore(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent
        .inclusion_tutorat_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes_tutores(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MonTutore>>> {
    json(
        st.ent
            .inclusion_mes_tutores_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn mon_tutorat(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<MonTutorat>>> {
    json(
        st.ent
            .inclusion_mon_tutorat_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
            .await,
    )
}
