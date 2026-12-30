//! Routes des R-transactions SEPA (socle 25, lot P4) : préfixe `/paiements/rtransactions`, `/paiements/referentiel-motifs`,
//! `/paiements/mes-incidents`. L'autorité est `ent-db` (`paiements_rtransactions.rs`) : droits (avis de banque : gestion ;
//! gestes de l'établissement et conclusion d'enquête : N3), cloisonnement par foyer payeur, journal. Aucun IBAN, jamais.
//! Types : `ent_types::paiements_rtransactions`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_rtransactions::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/rtransactions", get(liste).post(enregistrer))
        .route(
            "/paiements/rtransactions/revocation-lot",
            post(revoquer_lot),
        )
        .route("/paiements/rtransactions/{id}", get(detail))
        .route(
            "/paiements/rtransactions/{id}/representation",
            post(representer),
        )
        .route(
            "/paiements/rtransactions/{id}/enquete/preuve",
            post(joindre_preuve),
        )
        .route(
            "/paiements/rtransactions/{id}/enquete/conclusion",
            post(conclure),
        )
        .route("/paiements/referentiel-motifs", get(referentiel))
        .route("/paiements/mes-incidents", get(mes_incidents))
}

#[derive(Deserialize)]
struct Filtre {
    foyer_id: Option<Uuid>,
    #[serde(rename = "type")]
    nature: Option<String>,
}

async fn liste(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<RtransactionDto>>> {
    s.ent
        .rtransactions_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            f.foyer_id,
            f.nature.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn detail(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RtransactionDto>> {
    s.ent
        .rtransaction_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn enregistrer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EnregistrerRtransactionBody>,
) -> Res<(StatusCode, Json<RtransactionDto>)> {
    s.ent
        .enregistrer_rtransaction_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn revoquer_lot(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RevoquerLotBody>,
) -> Res<Json<RapportRevocationLotDto>> {
    s.ent
        .revoquer_lot_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn representer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RepresentationBody>,
) -> Res<Json<RtransactionDto>> {
    s.ent
        .representer_rtransaction_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn joindre_preuve(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RtransactionDto>> {
    s.ent
        .joindre_preuve_enquete_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn conclure(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConclureEnqueteBody>,
) -> Res<Json<RtransactionDto>> {
    s.ent
        .conclure_enquete_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn referentiel(_se: EntSession) -> Json<ReferentielMotifsDto> {
    Json(ent_db::paiements_rtransactions::referentiel_dto())
}

async fn mes_incidents(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<IncidentFamilleDto>>> {
    s.ent
        .incidents_famille_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}
