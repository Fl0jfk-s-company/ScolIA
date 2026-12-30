//! Routes du lot IN2a du socle 35 (inclusion) : besoins signalés, dossiers en préparation, avis du médecin
//! (`35_INCLUSION.md` §13.2, INC-110 à INC-119).
//!
//! L'autorité est `ent-db` (`inclusion_in2.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_in2::{
    AvisARendre, BesoinVue, ClorePayload, DossierVue, NouveauBesoin, OuvrirDossier,
    RendreAvisInclusion,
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
        .route("/inclusion/besoins", get(besoins).post(signaler))
        .route("/inclusion/besoins/{id}/sans-suite", post(sans_suite))
        .route("/inclusion/dossiers", get(dossiers).post(ouvrir))
        .route("/inclusion/dossiers/{id}", get(dossier))
        .route("/inclusion/dossiers/{id}/redaction", post(redaction))
        .route("/inclusion/dossiers/{id}/cloture", post(clore))
        .route("/inclusion/dossiers/{id}/avis", post(demander_avis))
        .route("/inclusion/dossiers/{id}/avis/reponse", post(rendre_avis))
        .route("/inclusion/avis-a-rendre", get(avis_a_rendre))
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

#[derive(Serialize)]
struct Cree {
    id: Uuid,
}

async fn signaler(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauBesoin>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_besoin_signaler_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn besoins(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<BesoinVue>>> {
    json(
        st.ent
            .inclusion_besoins_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn sans_suite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_besoin_sans_suite_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct FiltreDossiers {
    eleve: Option<Uuid>,
    #[serde(default)]
    clos: bool,
}

async fn dossiers(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDossiers>,
) -> Res<Json<Vec<DossierVue>>> {
    json(
        st.ent
            .inclusion_dossiers_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve, f.clos)
            .await,
    )
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(o): Json<OuvrirDossier>,
) -> Res<(StatusCode, Json<DossierVue>)> {
    st.ent
        .inclusion_dossier_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, o)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn dossier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierVue>> {
    json(
        st.ent
            .inclusion_dossier_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn redaction(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierVue>> {
    json(
        st.ent
            .inclusion_dossier_redaction_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ClorePayload>,
) -> Res<Json<DossierVue>> {
    json(
        st.ent
            .inclusion_dossier_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn demander_avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierVue>> {
    json(
        st.ent
            .inclusion_avis_demander_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn avis_a_rendre(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AvisARendre>>> {
    json(
        st.ent
            .inclusion_avis_a_rendre_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn rendre_avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<RendreAvisInclusion>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_avis_rendre_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
