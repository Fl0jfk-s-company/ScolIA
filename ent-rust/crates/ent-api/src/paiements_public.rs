//! Routes du lot P14 (établissement public). L'autorité est `ent-db` (`paiements_public.rs`) : régime public vérifié, droits,
//! ordonnateur jamais régisseur, versement par le seul régisseur, décision de poursuite par l'ordonnateur.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_public::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/public/regie", get(regie))
        .route("/paiements/public/regie/nomination", post(nommer))
        .route("/paiements/public/regie/fin", post(fin))
        .route("/paiements/public/regie/versements", post(verser))
        .route("/paiements/public/transmissions", get(transmissions).post(proposer))
        .route("/paiements/public/transmissions/{id}/decision", post(decider))
        .route("/paiements/public/organismes", get(organismes).post(attendre))
        .route("/paiements/public/organismes/{id}/recu", post(recu))
        .route("/paiements/public/organismes/{id}/relance.pdf", get(relance_pdf))
}

async fn regie(State(s): State<AppState>, se: EntSession) -> Res<Json<RegieDto>> {
    s.ent.regie_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn nommer(State(s): State<AppState>, se: EntSession, Json(b): Json<NommerRegisseurBody>) -> Res<(StatusCode, Json<NominationDto>)> {
    s.ent.regie_nommer_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn fin(State(s): State<AppState>, se: EntSession) -> Res<StatusCode> {
    s.ent.regie_fin_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(|_| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn verser(State(s): State<AppState>, se: EntSession, Json(b): Json<VerserRegieBody>) -> Res<(StatusCode, Json<VersementRegieDto>)> {
    s.ent.regie_verser_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn transmissions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<TransmissionDto>>> {
    s.ent.transmissions_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn proposer(State(s): State<AppState>, se: EntSession, Json(b): Json<ProposerTransmissionBody>) -> Res<(StatusCode, Json<TransmissionDto>)> {
    s.ent.transmission_proposer_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn decider(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<DecisionTransmissionBody>) -> Res<Json<TransmissionDto>> {
    s.ent.transmission_decider_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn organismes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<OrganismeAttenteDto>>> {
    s.ent.organismes_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn attendre(State(s): State<AppState>, se: EntSession, Json(b): Json<AttendreOrganismeBody>) -> Res<(StatusCode, Json<OrganismeAttenteDto>)> {
    s.ent.organisme_attendre_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn recu(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent.organisme_recu_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map(|_| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn relance_pdf(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let octets = s.ent.organisme_relance_pdf_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"relance-organisme.pdf\""),
        ],
        octets,
    )
        .into_response())
}
