//! Routes du lot EX6 du socle 38 (examens) : appel de salle, émargement, sortie, incidents, convocations (EXA-220 à 227).
//!
//! L'autorité est `ent-db` (`examens_ex6.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex6::{
    Convocation, Emargement, IncidentVue, LigneAppel, NouvelIncident, Sortie,
};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/examens/salles/{id}/appel", get(appel))
        .route("/examens/candidats/{id}/emargement", post(emarger))
        .route("/examens/candidats/{id}/sortie", post(sortie))
        .route(
            "/examens/epreuves/{id}/incidents",
            get(incidents).post(signaler),
        )
        .route("/examens/incidents/{id}/cloture", post(clore))
        .route("/examens/salles/{id}/temps-compense", post(compenser))
        .route("/examens/mes-convocations", get(convocations))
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

async fn appel(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LigneAppel>>> {
    json(
        st.ent
            .examens_appel_salle_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn emarger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<Emargement>,
) -> Res<StatusCode> {
    st.ent
        .examens_emarger_for_actor(s.etablissement_id, s.user_id, &s.role, id, e)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn sortie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(x): Json<Sortie>,
) -> Res<StatusCode> {
    st.ent
        .examens_sortie_for_actor(s.etablissement_id, s.user_id, &s.role, id, x)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn incidents(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<IncidentVue>>> {
    json(
        st.ent
            .examens_incidents_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn signaler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelIncident>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_incident_signaler_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn clore(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent
        .examens_incident_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn convocations(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<Convocation>>> {
    json(
        st.ent
            .examens_mes_convocations_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Debug, serde::Deserialize)]
struct TempsCompense {
    minutes: i32,
    motif: String,
}

async fn compenser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TempsCompense>,
) -> Res<StatusCode> {
    st.ent
        .examens_temps_compenser_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            t.minutes,
            &t.motif,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
