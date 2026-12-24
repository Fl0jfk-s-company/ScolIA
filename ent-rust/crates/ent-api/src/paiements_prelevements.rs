//! Routes des prélèvements (socle 25, lots P3a et P3b) : créancier versionné, pré-notifications, lots. Préfixes
//! `/paiements/creanciers`, `/paiements/prenotifications`, `/paiements/lots`. L'autorité est `ent-db`
//! (`paiements_creancier.rs`, `paiements_lots.rs`) : droits, second validateur, cloisonnement par établissement, journal.
//! Aucun IBAN complet n'est rendu. Types : `ent_types::paiements_prelevements`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_prelevements::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{attachment_response, map_db, tracer_acces};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/paiements/creanciers",
            get(creanciers).post(proposer_creancier),
        )
        .route(
            "/paiements/creanciers/{id}/validation",
            post(valider_creancier),
        )
        .route("/paiements/creanciers/{id}/refus", post(refuser_creancier))
        .route("/paiements/prenotifications", get(prenotifications))
        .route(
            "/paiements/prenotifications/preparer",
            post(preparer_prenotifications),
        )
        .route("/paiements/prenotifications/{id}/courrier", post(courrier))
        .route(
            "/paiements/prenotifications/{id}/annulation",
            post(annuler_prenotification),
        )
        .route("/paiements/lots", get(lots).post(preparer_lot))
        .route("/paiements/lots/{id}", get(lot))
        .route("/paiements/lots/{id}/validation", post(valider_lot))
        .route("/paiements/lots/{id}/fichier", get(fichier_lot))
        .route("/paiements/lots/{id}/remise", post(remettre_lot))
        .route("/paiements/lots/{id}/execution", post(constater_lot))
        .route("/paiements/lots/{id}/annulation", post(annuler_lot))
}

#[derive(Deserialize)]
struct FiltreFoyer {
    foyer_id: Option<Uuid>,
}

async fn creanciers(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<CreancierDto>>> {
    s.ent
        .creanciers_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn proposer_creancier(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ProposerCreancierBody>,
) -> Res<(StatusCode, Json<CreancierDto>)> {
    s.ent
        .proposer_creancier_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn valider_creancier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CreancierDto>> {
    s.ent
        .valider_creancier_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn refuser_creancier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<CreancierDto>> {
    s.ent
        .refuser_creancier_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn prenotifications(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreFoyer>,
) -> Res<Json<Vec<PrenotificationDto>>> {
    s.ent
        .prenotifications_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preparer_prenotifications(
    State(s): State<AppState>,
    se: EntSession,
    body: Option<Json<PreparerPrenotificationsBody>>,
) -> Res<Json<RapportPrenotificationsDto>> {
    let b = body.map(|j| j.0).unwrap_or_default();
    s.ent
        .preparer_prenotifications_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn courrier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemiseCourrierBody>,
) -> Res<Json<PrenotificationDto>> {
    s.ent
        .remise_courrier_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_prenotification(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<PrenotificationDto>> {
    s.ent
        .annuler_prenotification_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lots(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<LotDto>>> {
    s.ent
        .lots_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preparer_lot(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PreparerLotBody>,
) -> Res<(StatusCode, Json<LotDetailDto>)> {
    s.ent
        .preparer_lot_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotDetailDto>> {
    s.ent
        .lot_detail_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider_lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotDto>> {
    s.ent
        .valider_lot_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fichier_lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Result<Response, (StatusCode, String)> {
    let (contenu, nom, _) = s
        .ent
        .fichier_lot_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    tracer_acces(
        &s,
        &se,
        "export",
        "sepa",
        "Fichier de prélèvements pain.008",
    )
    .await?;
    attachment_response(contenu, &nom, "application/xml; charset=utf-8")
}

async fn remettre_lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<RemettreLotBody>>,
) -> Res<Json<LotDto>> {
    let b = body.map(|j| j.0).unwrap_or(RemettreLotBody {
        mode: None,
        reference: None,
        depose_le: None,
    });
    s.ent
        .remettre_lot_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn constater_lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ExecutionLotDto>> {
    s.ent
        .constater_lot_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerLotPrelevementBody>,
) -> Res<Json<LotDto>> {
    s.ent
        .annuler_lot_atteste_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b.motif,
            b.non_depose,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
