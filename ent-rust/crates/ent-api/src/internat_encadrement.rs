//! Routes `/internat/encadrement/*` — **encadrement de nuit** (socle 41, lot I6 ; `41_INTERNAT.md` §13 ; INT-210 à 214, 252).
//!
//! L'autorité est `ent-db` (`internat_encadrement.rs`) ; l'établissement et l'acteur viennent de la session. Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::internat_encadrement::{
    AstreinteSaisie, AstreinteVue, BesoinSaisie, BesoinVue, EtatNuit, ServiceSaisie, ServiceVue,
};
use ent_db::EntDbError;
use ent_types::internat_pilotage::{AstreinteAlerteDto, HonorabiliteDto, HonorabiliteSaisieDto};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/internat/encadrement/besoins",
            get(besoins).post(besoin_declarer),
        )
        .route(
            "/internat/encadrement/astreinte",
            get(astreinte).post(astreinte_declarer),
        )
        .route(
            "/internat/encadrement/astreinte/alertes",
            get(astreinte_alertes),
        )
        .route(
            "/internat/encadrement/astreinte/alertes/{id}/accuser",
            post(astreinte_accuser),
        )
        .route(
            "/internat/encadrement/planning",
            get(planning).post(service_planifier),
        )
        .route(
            "/internat/encadrement/planning/{id}",
            delete(service_retirer),
        )
        .route("/internat/encadrement/etat", get(etat))
        .route(
            "/internat/encadrement/honorabilite",
            get(honorabilite).post(honorabilite_enregistrer),
        )
        .route("/internat/encadrement/service/prise", post(prendre))
        .route("/internat/encadrement/service/fin", post(finir))
        .route(
            "/internat/encadrement/service/transmission",
            post(transmettre),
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

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Nuit {
    nuit: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Batiment {
    batiment_id: Uuid,
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

async fn besoins(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<BesoinVue>>> {
    json(
        st.ent
            .besoins_encadrement_a(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn besoin_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<BesoinSaisie>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .besoin_encadrement_declarer_a(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn astreinte(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AstreinteVue>>> {
    json(
        st.ent
            .astreinte_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await,
    )
}

async fn astreinte_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(a): Json<AstreinteSaisie>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .astreinte_declarer_a(s.etablissement_id, s.user_id, &s.role, &a)
            .await,
    )
}

async fn astreinte_alertes(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AstreinteAlerteDto>>> {
    json(
        st.ent
            .astreinte_alertes_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await,
    )
}

async fn astreinte_accuser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .astreinte_accuser_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await,
    )
}

async fn planning(
    State(st): State<AppState>,
    s: EntSession,
    Query(n): Query<Nuit>,
) -> Res<Json<Vec<ServiceVue>>> {
    json(
        st.ent
            .planning_nuit_a(s.etablissement_id, s.user_id, &s.role, n.nuit)
            .await,
    )
}

async fn service_planifier(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ServiceSaisie>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .service_nuit_planifier_a(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn service_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .service_nuit_retirer_a(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn etat(
    State(st): State<AppState>,
    s: EntSession,
    Query(n): Query<Nuit>,
) -> Res<Json<EtatNuit>> {
    json(
        st.ent
            .etat_nuit_a(s.etablissement_id, s.user_id, &s.role, n.nuit)
            .await,
    )
}

async fn honorabilite(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<HonorabiliteDto>>> {
    json(
        st.ent
            .honorabilite_lister_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await,
    )
}

async fn honorabilite_enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<HonorabiliteSaisieDto>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .honorabilite_enregistrer_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await,
    )
}

async fn prendre(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<Batiment>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .service_nuit_prendre_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                b.batiment_id,
                Utc::now(),
            )
            .await,
    )
}

async fn finir(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<Batiment>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .service_nuit_finir_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                b.batiment_id,
                Utc::now(),
            )
            .await,
    )
}

async fn transmettre(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<Batiment>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .service_nuit_transmettre_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                b.batiment_id,
                Utc::now(),
            )
            .await,
    )
}
