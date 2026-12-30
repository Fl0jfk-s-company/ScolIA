//! Routes du lot IN6 du socle 35 (inclusion) : aménagements d'examens (INC-215 à 224).
//!
//! L'autorité est `ent-db` (`inclusion_in6.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_in6::{
    AFaireVue, AccordeVue, CandidatVue, DecisionDemande, DemandeVue, NouvelleSession,
    PreparerDemande, SessionVue, SignerDemande,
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
        .route("/inclusion/examens/sessions", get(sessions).post(creer))
        .route("/inclusion/examens/sessions/{id}/fermeture", post(fermer))
        .route("/inclusion/examens/sessions/{id}/candidats", get(candidats))
        .route(
            "/inclusion/examens/sessions/{id}/demandes",
            get(demandes).post(preparer),
        )
        .route("/inclusion/examens/sessions/{id}/accordes", get(accordes))
        .route("/inclusion/examens/a-faire", get(a_faire))
        .route("/inclusion/examens/demandes/{id}/abandon", post(abandonner))
        .route("/inclusion/examens/demandes/{id}/depot", post(deposer))
        .route("/inclusion/examens/demandes/{id}/decision", post(decider))
        .route("/inclusion/examens/demandes/{id}/signature", post(signer))
        .route("/inclusion/mes-demandes-examen", get(mes_demandes))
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

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleSession>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_session_examen_creer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn sessions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SessionVue>>> {
    json(
        st.ent
            .inclusion_sessions_examen_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn fermer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_session_examen_fermer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn candidats(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<CandidatVue>>> {
    json(
        st.ent
            .inclusion_examen_candidats_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn demandes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DemandeVue>>> {
    json(
        st.ent
            .inclusion_demandes_examen_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn preparer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PreparerDemande>,
) -> Res<(StatusCode, Json<DemandeVue>)> {
    st.ent
        .inclusion_demande_examen_preparer_for_actor(s.etablissement_id, s.user_id, &s.role, id, p)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn accordes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AccordeVue>>> {
    json(
        st.ent
            .inclusion_examen_accordes_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn a_faire(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AFaireVue>>> {
    json(
        st.ent
            .inclusion_examens_a_faire_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn abandonner(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_demande_examen_abandonner_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn deposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DemandeVue>> {
    json(
        st.ent
            .inclusion_demande_examen_deposer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DecisionDemande>,
) -> Res<Json<DemandeVue>> {
    json(
        st.ent
            .inclusion_demande_examen_decider_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d,
            )
            .await,
    )
}

async fn signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerDemande>,
) -> Res<Json<DemandeVue>> {
    json(
        st.ent
            .inclusion_demande_examen_signer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                b,
            )
            .await,
    )
}

async fn mes_demandes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<DemandeVue>>> {
    json(
        st.ent
            .inclusion_mes_demandes_examen_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.eleve,
            )
            .await,
    )
}
