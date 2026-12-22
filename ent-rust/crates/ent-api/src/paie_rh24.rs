//! Routes HTTP de états mensuels vers les payeurs externes (RH24) (socle 49, paie).
//!
//! L'autorité est `ent-db` : **aucun contrôle de rôle codé en dur ici**. Aucune réponse n'est mise en cache.

#![allow(clippy::too_many_arguments)]

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::paie_rh::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/payeurs", get(h_rh_payeurs_a).post(h_rh_declarer_payeur_a))
        .route("/rh/payeurs/{id}/etats", post(h_rh_preparer_etat_a))
        .route("/rh/etats/du-mois", get(h_rh_etats_du_mois_a))
        .route("/rh/etats/en-retard", get(h_rh_etats_en_retard_a))
        .route("/rh/etats/{id}", get(h_rh_etat_payeur_a))
        .route("/rh/etats/{id}/lignes", post(h_rh_saisir_ligne_etat_a))
        .route("/rh/etats/{id}/controle", post(h_rh_controler_etat_a))
        .route("/rh/etats/{id}/arret", post(h_rh_arreter_etat_a))
        .route("/rh/etats/{id}/remise", post(h_rh_remettre_etat_a))
        .route("/rh/etats/{id}/accuse", post(h_rh_accuser_etat_a))
        .route("/rh/etats/{id}/rectificatif", post(h_rh_rectifier_etat_a))
        .route("/rh/etats/{id}/agents-en-retard", get(h_rh_agents_etat_en_retard_a))
        .route("/rh/etats/lignes/{id}", delete(h_rh_retirer_ligne_etat_a))
        .route("/rh/moi/etat-service", get(h_rh_mon_etat_service_a))
        .route("/rh/etats/{id}/contestations", post(h_rh_contester_etat_a).get(h_rh_contestations_etat_a))
        .route("/rh/etats/contestations/{id}/traitement", post(h_rh_traiter_contestation_a))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

/// `GET /rh/payeurs`
async fn h_rh_payeurs_a(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<PayeurExterneDto>>> {
    st.ent
        .rh_payeurs_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/payeurs`
async fn h_rh_declarer_payeur_a(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DeclarerPayeurBody>,
) -> Res<(StatusCode, Json<PayeurExterneDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_declarer_payeur_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `POST /rh/payeurs/{id}/etats`
async fn h_rh_preparer_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PreparerEtatBody>,
) -> Res<(StatusCode, Json<EtatPayeurDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_preparer_etat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhEtatsDuMoisA {
    mois: NaiveDate,
}

/// `GET /rh/etats/du-mois`
async fn h_rh_etats_du_mois_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhEtatsDuMoisA>,
) -> Res<Json<Vec<EtatPayeurDto>>> {
    let maintenant = Utc::now();
    st.ent
        .rh_etats_du_mois_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.mois,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/etats/en-retard`
async fn h_rh_etats_en_retard_a(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<Uuid>>> {
    let maintenant = Utc::now();
    st.ent
        .rh_etats_en_retard_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/etats/{id}`
async fn h_rh_etat_payeur_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EtatPayeurDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_etat_payeur_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/etats/{id}/lignes`
async fn h_rh_saisir_ligne_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SaisirLigneEtatBody>,
) -> Res<(StatusCode, Json<EtatPayeurLigneDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_saisir_ligne_etat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `POST /rh/etats/{id}/controle` (le contrôle fait avancer l'état).
async fn h_rh_controler_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ControleEtatDto>>> {
    st.ent
        .rh_controler_etat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/etats/{id}/arret`
async fn h_rh_arreter_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EtatPayeurDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_arreter_etat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/etats/{id}/remise`
async fn h_rh_remettre_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemettreEtatBody>,
) -> Res<Json<EtatPayeurDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_remettre_etat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/etats/{id}/accuse`
async fn h_rh_accuser_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AccuserEtatBody>,
) -> Res<Json<EtatPayeurDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_accuser_etat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/etats/{id}/rectificatif`
async fn h_rh_rectifier_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<EtatPayeurDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_rectifier_etat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `GET /rh/etats/{id}/agents-en-retard`
async fn h_rh_agents_etat_en_retard_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Uuid>>> {
    let maintenant = Utc::now();
    st.ent
        .rh_agents_etat_en_retard_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `DELETE /rh/etats/lignes/{id}`
async fn h_rh_retirer_ligne_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .rh_retirer_ligne_etat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhMonEtatServiceA {
    mois: NaiveDate,
}

/// `GET /rh/moi/etat-service`
async fn h_rh_mon_etat_service_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhMonEtatServiceA>,
) -> Res<Json<Vec<MonEtatServiceDto>>> {
    st.ent
        .rh_mon_etat_service_a(
            s.etablissement_id,
            s.user_id,
            q.mois,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/etats/{id}/contestations`
async fn h_rh_contester_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContesterEtatBody>,
) -> Res<(StatusCode, Json<ContestationEtatDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_contester_etat_a(
            s.etablissement_id,
            s.user_id,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `GET /rh/etats/{id}/contestations`
async fn h_rh_contestations_etat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ContestationEtatDto>>> {
    st.ent
        .rh_contestations_etat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/etats/contestations/{id}/traitement`
async fn h_rh_traiter_contestation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TraiterContestationBody>,
) -> Res<StatusCode> {
    let maintenant = Utc::now();
    st.ent
        .rh_traiter_contestation_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
