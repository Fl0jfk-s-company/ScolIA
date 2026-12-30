//! Routes du lot EX4 du socle 38 (examens) : surveillances, indisponibilités, proposition équitable (EXA-150 à 157).
//!
//! L'autorité est `ent-db` (`examens_ex4.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex4::{
    DemandeProposition, MaSurveillance, NouvelleIndisponibilite, NouvelleSurveillance, Proposition,
    SurveillanceVue,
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
        .route("/examens/salles/{id}/surveillances", post(ajouter))
        .route("/examens/surveillances/{id}/retrait", post(retirer))
        .route("/examens/epreuves/{id}/surveillances", get(liste))
        .route(
            "/examens/epreuves/{id}/surveillances/proposition",
            post(proposer),
        )
        .route(
            "/examens/epreuves/{id}/surveillances/application",
            post(appliquer),
        )
        .route("/examens/mes-surveillances", get(miennes))
        .route("/examens/indisponibilites", post(indisponibilite))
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

async fn ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleSurveillance>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_surveillance_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_surveillance_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SurveillanceVue>>> {
    json(
        st.ent
            .examens_surveillances_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn proposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DemandeProposition>,
) -> Res<Json<Proposition>> {
    json(
        st.ent
            .examens_surveillances_proposer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d,
                false,
            )
            .await,
    )
}

async fn appliquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DemandeProposition>,
) -> Res<Json<Proposition>> {
    json(
        st.ent
            .examens_surveillances_proposer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d,
                true,
            )
            .await,
    )
}

async fn miennes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MaSurveillance>>> {
    json(
        st.ent
            .examens_mes_surveillances_for_actor(s.etablissement_id, s.user_id)
            .await,
    )
}

async fn indisponibilite(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleIndisponibilite>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_indisponibilite_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}
