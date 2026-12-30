//! Socle 17, lots AN8 et AN12 : représentants, partenaires, pastorale et écran du hall.
//!
//! Une seule route est publique : `POST /affichage/flux` (jeton d'appareil dans le corps, jamais dans l'adresse ;
//! débit limité par `anti_abus::regle` ; réponse `no-store`).

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::publications::{ConfirmationPublication, PublicationVue};
use ent_types::publications_an8::*;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/publications/mandats", get(mandats).post(creer_mandat))
        .route("/publications/mandats/miens", get(mes_mandats))
        .route("/publications/mandats/{id}/retirer", post(retirer_mandat))
        .route("/publications/representants", get(mes_rep).post(creer_rep))
        .route("/publications/representants/toutes", get(toutes_rep))
        .route("/publications/representants/{id}/apercu", post(apercu_rep))
        .route(
            "/publications/representants/{id}/publier",
            post(publier_rep),
        )
        .route(
            "/publications/representants/{id}/retirer",
            post(retirer_rep),
        )
        .route(
            "/publications/representants/{id}/suspendre",
            post(suspendre),
        )
        .route("/publications/representants/{id}/suite", post(suite))
        .route("/publications/partenaires", post(partenaire))
        .route("/publications/pastorale", post(pastorale))
        .route("/publications/ecrans", get(ecrans).post(declarer))
        .route("/publications/ecrans/candidates", get(candidates))
        .route("/publications/ecrans/{id}/revoquer", post(revoquer))
        .route("/publications/{id}/ecran", post(marquer))
        .route("/affichage/flux", post(flux))
}

fn ok() -> Json<Value> {
    Json(json!({ "ok": true }))
}

#[derive(Deserialize)]
struct MotifBody {
    motif: String,
}

#[derive(Deserialize)]
struct SuiteBody {
    suite: String,
}

async fn mandats(State(s): State<AppState>, se: EntSession) -> Res<Vec<MandatDto>> {
    s.ent
        .pub_mandats_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_mandats(State(s): State<AppState>, se: EntSession) -> Res<Vec<MandatDto>> {
    s.ent
        .pub_mandats_miens_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_mandat(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<MandatBody>,
) -> Res<Value> {
    s.ent
        .pub_mandat_creer_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(|_| ok())
        .map_err(map_db)
}

async fn retirer_mandat(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Value> {
    s.ent
        .pub_mandat_retirer_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|_| ok())
        .map_err(map_db)
}

async fn mes_rep(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Vec<PublicationRepresentantDto>> {
    s.ent
        .pub_rep_liste_for_actor(se.etablissement_id, se.user_id, &se.role, false)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn toutes_rep(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Vec<PublicationRepresentantDto>> {
    s.ent
        .pub_rep_liste_for_actor(se.etablissement_id, se.user_id, &se.role, true)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_rep(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RedactionRepresentantBody>,
) -> Res<Value> {
    s.ent
        .pub_rep_creer_for_actor(se.etablissement_id, se.user_id, b)
        .await
        .map(|id| Json(json!({ "id": id })))
        .map_err(map_db)
}

async fn apercu_rep(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ApercuRepresentantDto> {
    s.ent
        .pub_rep_apercu_for_actor(se.etablissement_id, se.user_id, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn publier_rep(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmationPublication>,
) -> Res<ApercuRepresentantDto> {
    s.ent
        .pub_rep_publier_for_actor(se.etablissement_id, se.user_id, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_rep(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Value> {
    s.ent
        .pub_rep_retirer_for_actor(se.etablissement_id, se.user_id, id, &b.motif)
        .await
        .map(|_| ok())
        .map_err(map_db)
}

async fn suspendre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SuspensionBody>,
) -> Res<Value> {
    s.ent
        .pub_suspendre_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(|_| ok())
        .map_err(map_db)
}

async fn suite(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SuiteBody>,
) -> Res<Value> {
    s.ent
        .pub_suspension_suite_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.suite)
        .await
        .map(|_| ok())
        .map_err(map_db)
}

async fn partenaire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PartenaireBody>,
) -> Res<PublicationVue> {
    s.ent
        .pub_partenaire_creer_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn pastorale(State(s): State<AppState>, se: EntSession) -> Res<Value> {
    s.ent
        .pub_pastorale_activer_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(|_| ok())
        .map_err(map_db)
}

async fn ecrans(State(s): State<AppState>, se: EntSession) -> Res<Vec<EcranDto>> {
    s.ent
        .pub_ecrans_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn declarer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EcranBody>,
) -> Res<EcranCreeDto> {
    s.ent
        .pub_ecran_declarer_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn revoquer(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Value> {
    s.ent
        .pub_ecran_revoquer_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|_| ok())
        .map_err(map_db)
}

async fn candidates(State(s): State<AppState>, se: EntSession) -> Res<Vec<CandidateEcranDto>> {
    s.ent
        .pub_ecran_candidates_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn marquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MarqueEcranBody>,
) -> Res<Value> {
    s.ent
        .pub_ecran_marquer_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(|_| ok())
        .map_err(map_db)
}

/// Public, sans session.
async fn flux(State(s): State<AppState>, Json(b): Json<JetonEcranBody>) -> impl IntoResponse {
    let r = s
        .ent
        .pub_ecran_flux(&b.jeton)
        .await
        .map(Json)
        .map_err(map_db);
    ([(header::CACHE_CONTROL, "no-store")], r)
}
