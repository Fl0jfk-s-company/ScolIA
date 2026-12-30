//! Routes du lot EX1 du socle 38 (examens) : référentiels, calendrier, règles (EXA-101 à 106).
//!
//! L'autorité est `ent-db` (`examens_ex1.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex1::{
    CertificationVue, DateVue, MajRegles, MesureRefVue, NouvelleCertification, NouvelleDate,
    NouvelleMesureRef, ReglesVue,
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
        .route("/examens/mesures", get(mesures).post(mesure_ajouter))
        .route("/examens/mesures/chargement", post(mesures_charger))
        .route("/examens/mesures/{id}/archivage", post(mesure_archiver))
        .route("/examens/calendrier", get(calendrier).post(date_ajouter))
        .route("/examens/calendrier/{id}/retrait", post(date_retirer))
        .route("/examens/regles", get(regles).put(regles_maj))
        .route(
            "/examens/certifications",
            get(certifications).post(certification_ajouter),
        )
        .route(
            "/examens/certifications/chargement",
            post(certifications_charger),
        )
        .route(
            "/examens/certifications/{id}/archivage",
            post(certification_archiver),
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

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct Ajoutes {
    ajoutes: usize,
}

#[derive(Debug, Deserialize)]
struct FiltreMesures {
    #[serde(default)]
    archivees: bool,
}

#[derive(Debug, Deserialize)]
struct FiltreAnnee {
    annee: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Archivage {
    archiver: bool,
}

async fn mesures(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreMesures>,
) -> Res<Json<Vec<MesureRefVue>>> {
    json(
        st.ent
            .examens_mesures_for_actor(s.etablissement_id, s.user_id, &s.role, f.archivees)
            .await,
    )
}

async fn mesures_charger(State(st): State<AppState>, s: EntSession) -> Res<Json<Ajoutes>> {
    json(
        st.ent
            .examens_mesures_charger_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map(|ajoutes| Ajoutes { ajoutes }),
    )
}

async fn mesure_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleMesureRef>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_mesure_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn mesure_archiver(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<Archivage>,
) -> Res<StatusCode> {
    st.ent
        .examens_mesure_archiver_for_actor(s.etablissement_id, s.user_id, &s.role, id, a.archiver)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn calendrier(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<Json<Vec<DateVue>>> {
    json(
        st.ent
            .examens_calendrier_for_actor(s.etablissement_id, s.user_id, &s.role, f.annee)
            .await,
    )
}

async fn date_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleDate>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_date_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn date_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_date_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn regles(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglesVue>> {
    json(
        st.ent
            .examens_regles_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regles_maj(
    State(st): State<AppState>,
    s: EntSession,
    Json(m): Json<MajRegles>,
) -> Res<Json<ReglesVue>> {
    json(
        st.ent
            .examens_regles_maj_for_actor(s.etablissement_id, s.user_id, &s.role, m)
            .await,
    )
}

async fn certifications(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<CertificationVue>>> {
    json(
        st.ent
            .examens_certifications_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn certifications_charger(State(st): State<AppState>, s: EntSession) -> Res<Json<Ajoutes>> {
    json(
        st.ent
            .examens_certifications_charger_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map(|ajoutes| Ajoutes { ajoutes }),
    )
}

async fn certification_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleCertification>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_certification_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn certification_archiver(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<Archivage>,
) -> Res<StatusCode> {
    st.ent
        .examens_certification_archiver_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            a.archiver,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
