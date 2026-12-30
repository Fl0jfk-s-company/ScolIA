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
use ent_db::examens_ex4b::{EchangeOuvert, HeuresSurveillant};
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
        .route("/examens/surveillances/{id}/echange", post(echange))
        .route("/examens/surveillances/{id}/reprise", post(reprise))
        .route("/examens/echanges", get(echanges))
        .route("/examens/epreuves/{id}/surveillances/bilan", get(bilan))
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

#[derive(Debug, serde::Deserialize)]
struct Echange {
    demander: bool,
}

async fn echange(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<Echange>,
) -> Res<StatusCode> {
    st.ent
        .examens_echange_demander_for_actor(s.etablissement_id, s.user_id, id, e.demander)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn reprise(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_echange_reprendre_for_actor(s.etablissement_id, s.user_id, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn echanges(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EchangeOuvert>>> {
    json(
        st.ent
            .examens_echanges_ouverts_for_actor(s.etablissement_id, s.user_id)
            .await,
    )
}

async fn bilan(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<HeuresSurveillant>>> {
    json(
        st.ent
            .examens_surveillances_bilan_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
