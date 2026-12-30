//! Routes du lot EX5 du socle 38 (examens) : décisions d'aménagement et mesures appliquées (EXA-150 à 156).
//!
//! L'autorité est `ent-db` (`examens_ex5.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex5::{ApplicationVue, DecisionVue, NouvelleDecision, Recours};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/examens/amenagements/decisions",
            post(decision_enregistrer),
        )
        .route(
            "/examens/eleves/{id}/amenagements/decisions",
            get(decisions),
        )
        .route(
            "/examens/amenagements/decisions/{id}/recours",
            post(recours),
        )
        .route(
            "/examens/epreuves/{id}/mesures/application",
            post(appliquer),
        )
        .route("/examens/epreuves/{id}/mesures", get(appliquees))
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

#[derive(Debug, Serialize)]
struct Nombre {
    candidats_avec_mesures: i64,
}

async fn decision_enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleDecision>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_decision_enregistrer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn decisions(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DecisionVue>>> {
    json(
        st.ent
            .examens_decisions_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn recours(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Recours>,
) -> Res<StatusCode> {
    st.ent
        .examens_decision_recours_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn appliquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Nombre>> {
    json(
        st.ent
            .examens_mesures_appliquer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map(|n| Nombre {
                candidats_avec_mesures: n,
            }),
    )
}

async fn appliquees(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ApplicationVue>>> {
    json(
        st.ent
            .examens_mesures_appliquees_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
