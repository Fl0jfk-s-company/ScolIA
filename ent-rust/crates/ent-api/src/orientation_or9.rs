//! Routes du lot OR9 du socle 37 (orientation) : devenir des anciens élèves, consentements, indicateurs (ORI-330 à 336).
//!
//! L'autorité est `ent-db` (`orientation_or9.rs`). **Aucun contrôle de rôle codé en dur ici**, aucune page publique (R-OR22), aucune réponse
//! mise en cache.

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::orientation_or9::{
    AncienConsentant, ConsentementVue, DeclarationDevenir, DeductionDevenir, DevenirVue,
    IndicateurDevenir,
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
        .route("/orientation/devenir", get(devenir).put(declarer))
        .route("/orientation/devenir/effacement", post(effacer))
        .route("/orientation/devenir/deduction", post(deduire))
        .route("/orientation/devenir/indicateurs", get(indicateurs))
        .route(
            "/orientation/anciens/consentements",
            get(consentements).post(consentir),
        )
        .route("/orientation/anciens/consentements/retrait", post(retirer))
        .route("/orientation/anciens/consentants", get(consentants))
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
struct Cible {
    eleve_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Nature {
    nature: String,
}

async fn devenir(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Cible>,
) -> Res<Json<Option<DevenirVue>>> {
    json(
        st.ent
            .orientation_devenir_for_actor(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await,
    )
}

async fn declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<DeclarationDevenir>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_devenir_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, d)
            .await,
    )
}

async fn effacer(State(st): State<AppState>, s: EntSession) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_devenir_effacer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn deduire(State(st): State<AppState>, s: EntSession) -> Res<Json<DeductionDevenir>> {
    json(
        st.ent
            .orientation_devenir_deduire_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn indicateurs(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<IndicateurDevenir>>> {
    json(
        st.ent
            .orientation_devenir_indicateurs_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn consentements(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ConsentementVue>>> {
    json(
        st.ent
            .orientation_consentements_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn consentir(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<Nature>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_consentement_donner_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                n.nature,
            )
            .await,
    )
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<Nature>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_consentement_retirer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                n.nature,
            )
            .await,
    )
}

async fn consentants(
    State(st): State<AppState>,
    s: EntSession,
    Query(n): Query<Nature>,
) -> Res<Json<Vec<AncienConsentant>>> {
    json(
        st.ent
            .orientation_anciens_consentants_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                n.nature,
            )
            .await,
    )
}
