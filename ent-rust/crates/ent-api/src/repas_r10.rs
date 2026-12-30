//! Routes du socle 40, lot R10 et carte avec photo : QR de l'élève, liste du self sans réseau, envoi des gestes,
//! réglages et cartes en lot. L'établissement et l'acteur viennent de la session ; `ent-db` juge les droits.
//! **Aucune route sans session.**

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use domain_eleve::RepasActiviteKind;
use ent_db::{ListeSecours, LotCartes, QrJour, ReglageSelfMobile, ResultatGeste};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/repas/qr", get(qr))
        .route("/repas/self/liste-secours", get(liste_secours))
        .route("/repas/self/geste", post(geste))
        .route("/repas/reglage-mobile", get(reglage).post(poser_reglage))
        .route("/repas/cartes/lot", post(cartes_lot))
}

async fn qr(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<QrJour>>> {
    s.ent
        .repas_qr_for_actor(se.etablissement_id, &se.role, se.user_id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn liste_secours(State(s): State<AppState>, se: EntSession) -> Res<Json<ListeSecours>> {
    s.ent
        .repas_liste_self_for_actor(se.etablissement_id, &se.role, se.user_id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Geste {
    #[serde(default)]
    badge: Option<String>,
    #[serde(default)]
    eleve_id: Option<Uuid>,
    kind: String,
    /// Heure du geste sur l'appareil (UTC).
    a: DateTime<Utc>,
}

async fn geste(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Geste>,
) -> Res<Json<ResultatGeste>> {
    let kind = RepasActiviteKind::parse(&b.kind).ok_or((
        StatusCode::UNPROCESSABLE_ENTITY,
        "service inconnu".to_string(),
    ))?;
    s.ent
        .self_geste_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            b.badge.as_deref(),
            b.eleve_id,
            kind,
            b.a,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reglage(State(s): State<AppState>, se: EntSession) -> Res<Json<ReglageSelfMobile>> {
    s.ent
        .repas_reglage_mobile_for_actor(se.etablissement_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn poser_reglage(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglageSelfMobile>,
) -> Res<StatusCode> {
    s.ent
        .repas_reglage_mobile_poser_for_actor(se.etablissement_id, &se.role, se.user_id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct Lot {
    classe: String,
    #[serde(default)]
    remplacer: bool,
}

async fn cartes_lot(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Lot>,
) -> Res<Json<LotCartes>> {
    s.ent
        .cartes_lot_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            &b.classe,
            b.remplacer,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
