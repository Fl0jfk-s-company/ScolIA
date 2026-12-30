//! Routes du lot IN5a du socle 35 (inclusion) : réunions d'équipe (INC-200 à INC-209).
//!
//! L'autorité est `ent-db` (`inclusion_in5a.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_db::inclusion_in5a::{
    AjouterConvoque, AnnulerReunion, CompteRenduAjoute, CompteRenduVue, Convocable, MaConvocation,
    NouveauCompteRendu, PlanifierReunion, ReporterReunion, ReunionVue, TenirReunion,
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
        .route("/inclusion/reunions", get(historique).post(planifier))
        .route("/inclusion/reunions/{id}/report", post(reporter))
        .route("/inclusion/reunions/{id}/annulation", post(annuler))
        .route("/inclusion/reunions/{id}/convoques", post(convoquer))
        .route("/inclusion/reunions/{id}/convocables", get(convocables))
        .route(
            "/inclusion/reunions/{id}/convoques/{participant}",
            delete(deconvoquer),
        )
        .route("/inclusion/reunions/{id}/tenue", post(tenir))
        .route(
            "/inclusion/reunions/{id}/comptes-rendus",
            get(comptes_rendus).post(compte_rendu),
        )
        .route("/inclusion/reunions/{id}/diffusion", post(diffuser))
        .route("/inclusion/mes-convocations", get(mes_convocations))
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

#[derive(Debug, Deserialize)]
struct FiltreEleve {
    eleve: Uuid,
}

async fn planifier(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<PlanifierReunion>,
) -> Res<(StatusCode, Json<ReunionVue>)> {
    st.ent
        .inclusion_reunion_planifier_for_actor(s.etablissement_id, s.user_id, &s.role, p)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn historique(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<ReunionVue>>> {
    json(
        st.ent
            .inclusion_reunions_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
            .await,
    )
}

async fn reporter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReporterReunion>,
) -> Res<Json<ReunionVue>> {
    json(
        st.ent
            .inclusion_reunion_reporter_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
            .await,
    )
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AnnulerReunion>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_reunion_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, a)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn convoquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<AjouterConvoque>,
) -> Res<Json<ReunionVue>> {
    json(
        st.ent
            .inclusion_reunion_convoquer_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn convocables(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Convocable>>> {
    json(
        st.ent
            .inclusion_reunion_convocables_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn deconvoquer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, participant)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_reunion_deconvoquer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            participant,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn tenir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TenirReunion>,
) -> Res<Json<ReunionVue>> {
    json(
        st.ent
            .inclusion_reunion_tenir_for_actor(s.etablissement_id, s.user_id, &s.role, id, t)
            .await,
    )
}

async fn compte_rendu(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouveauCompteRendu>,
) -> Res<(StatusCode, Json<CompteRenduAjoute>)> {
    st.ent
        .inclusion_reunion_compte_rendu_ajouter_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            n,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn comptes_rendus(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<CompteRenduVue>>> {
    json(
        st.ent
            .inclusion_reunion_comptes_rendus_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn diffuser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_reunion_diffuser_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct LangueQuery {
    langue: Option<String>,
}

async fn mes_convocations(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<LangueQuery>,
) -> Res<Json<Vec<MaConvocation>>> {
    json(
        st.ent
            .inclusion_mes_convocations_langue_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.langue.as_deref(),
            )
            .await,
    )
}
