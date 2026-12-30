//! Routes HTTP de entretiens professionnels et formation (RH8) (socle 49, paie).
//!
//! L'autorité est `ent-db` : **aucun contrôle de rôle codé en dur ici**. Aucune réponse n'est mise en cache.

#![allow(clippy::too_many_arguments)]

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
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
        .route("/rh/entretiens/echeances", get(h_rh_echeances_entretiens_a))
        .route("/rh/entretiens", get(h_rh_entretiens_a))
        .route("/rh/suivi/salaries", get(h_rh_suivi_salaries_a))
        .route("/rh/moi/suivi", get(h_rh_mon_suivi_a))
        .route(
            "/rh/obligations",
            get(h_rh_obligations).post(h_rh_definir_obligation),
        )
        .route(
            "/rh/obligations/{id}/retrait",
            post(h_rh_retirer_obligation),
        )
        .route("/rh/obligations/suivi", get(h_rh_suivi_obligations))
        .route(
            "/rh/obligations/attestations",
            post(h_rh_attester_obligation),
        )
        .route("/rh/moi/obligations", get(h_rh_mes_obligations))
        .route(
            "/rh/reglages-suivi",
            get(h_rh_reglages_suivi_a).put(h_rh_fixer_reglages_suivi_a),
        )
        .route(
            "/rh/salaries/{id}/entretiens",
            post(h_rh_planifier_entretien_a).get(h_rh_entretiens_du_salarie_a),
        )
        .route("/rh/entretiens/{id}", get(h_rh_entretien_a))
        .route("/rh/entretiens/{id}/tenue", post(h_rh_tenir_entretien_a))
        .route(
            "/rh/entretiens/{id}/annulation",
            post(h_rh_annuler_entretien_a),
        )
        .route(
            "/rh/entretiens/{id}/parties",
            post(h_rh_ecrire_partie_entretien_a),
        )
        .route(
            "/rh/entretiens/{id}/signatures/{partie}",
            post(h_rh_signer_partie_entretien_a),
        )
        .route(
            "/rh/salaries/{id}/formations",
            post(h_rh_demander_formation_a).get(h_rh_historique_formation_a),
        )
        .route(
            "/rh/formations/{id}/decision",
            post(h_rh_decider_formation_a),
        )
        .route(
            "/rh/formations/{id}/inscription",
            post(h_rh_inscrire_formation_a),
        )
        .route(
            "/rh/formations/{id}/attestation",
            post(h_rh_attester_formation_a),
        )
        .route("/rh/formations/{id}/opco", post(h_rh_opco_formation_a))
        .route(
            "/rh/formations/{id}/annulation",
            post(h_rh_annuler_formation_a),
        )
        .route("/rh/formations/plan/{annee}", get(h_rh_plan_formation_a))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn h_rh_entretiens_a(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<EntretienListeDto>>> {
    st.ent
        .rh_entretiens_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn h_rh_suivi_salaries_a(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_types::paie_rh7::SalarieChoixDto>>> {
    st.ent
        .rh_suivi_salaries_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn h_rh_mon_suivi_a(State(st): State<AppState>, s: EntSession) -> Res<Json<MonSuiviDto>> {
    st.ent
        .rh_mon_suivi_a(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn h_rh_reglages_suivi_a(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ReglagesSuiviDto>> {
    st.ent
        .rh_reglages_suivi_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn h_rh_fixer_reglages_suivi_a(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglagesSuiviDto>,
) -> Res<Json<ReglagesSuiviDto>> {
    st.ent
        .rh_fixer_reglages_suivi_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn h_rh_obligations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ObligationDto>>> {
    st.ent
        .rh_obligations_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn h_rh_definir_obligation(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DefinirObligationBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_definir_obligation_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn h_rh_retirer_obligation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .rh_retirer_obligation_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn h_rh_suivi_obligations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<SituationObligationDto>>> {
    st.ent
        .rh_suivi_obligations_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            domain_eleve::horloge::date_paris(Utc::now()),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn h_rh_attester_obligation(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AttesterObligationBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_attester_obligation_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn h_rh_mes_obligations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<SituationObligationDto>>> {
    st.ent
        .rh_mes_obligations_a(
            s.etablissement_id,
            s.user_id,
            domain_eleve::horloge::date_paris(Utc::now()),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

#[derive(Debug, Deserialize)]
struct QRhEcheancesEntretiensA {
    au: Option<NaiveDate>,
    horizon_jours: Option<u32>,
}

/// `GET /rh/entretiens/echeances`
async fn h_rh_echeances_entretiens_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhEcheancesEntretiensA>,
) -> Res<Json<Vec<EcheanceEntretienDto>>> {
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_echeances_entretiens_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
            q.horizon_jours.unwrap_or(60),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/entretiens`
async fn h_rh_planifier_entretien_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PlanifierEntretienBody>,
) -> Res<(StatusCode, Json<EntretienDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_planifier_entretien_a(s.etablissement_id, s.user_id, &s.role, id, &b, maintenant)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `GET /rh/salaries/{id}/entretiens`
async fn h_rh_entretiens_du_salarie_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EntretienDto>>> {
    st.ent
        .rh_entretiens_du_salarie_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/entretiens/{id}`
async fn h_rh_entretien_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EntretienDto>> {
    st.ent
        .rh_entretien_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhTenirEntretienA {
    tenu_le: Option<NaiveDate>,
}

/// `POST /rh/entretiens/{id}/tenue`
async fn h_rh_tenir_entretien_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<QRhTenirEntretienA>,
) -> Res<Json<EntretienDto>> {
    let maintenant = Utc::now();
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_tenir_entretien_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            q.tenu_le.unwrap_or(aujourdhui),
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/entretiens/{id}/annulation`
async fn h_rh_annuler_entretien_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let maintenant = Utc::now();
    st.ent
        .rh_annuler_entretien_a(s.etablissement_id, s.user_id, &s.role, id, maintenant)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// `POST /rh/entretiens/{id}/parties`
async fn h_rh_ecrire_partie_entretien_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EcrirePartieBody>,
) -> Res<Json<EntretienDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_ecrire_partie_entretien_a(s.etablissement_id, s.user_id, &s.role, id, &b, maintenant)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/entretiens/{id}/signatures/{partie}`
async fn h_rh_signer_partie_entretien_a(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, partie)): Path<(Uuid, String)>,
) -> Res<Json<EntretienDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_signer_partie_entretien_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &partie,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/formations`
async fn h_rh_demander_formation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemanderFormationBody>,
) -> Res<(StatusCode, Json<FormationDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_demander_formation_a(s.etablissement_id, s.user_id, &s.role, id, &b, maintenant)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `GET /rh/salaries/{id}/formations`
async fn h_rh_historique_formation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<FormationDto>>> {
    st.ent
        .rh_historique_formation_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/formations/{id}/decision`
async fn h_rh_decider_formation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderFormationBody>,
) -> Res<Json<FormationDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_decider_formation_a(s.etablissement_id, s.user_id, &s.role, id, &b, maintenant)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/formations/{id}/inscription`
async fn h_rh_inscrire_formation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InscrireFormationBody>,
) -> Res<Json<FormationDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_inscrire_formation_a(s.etablissement_id, s.user_id, &s.role, id, &b, maintenant)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhAttesterFormationA {
    attestation_le: Option<NaiveDate>,
}

/// `POST /rh/formations/{id}/attestation`
async fn h_rh_attester_formation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<QRhAttesterFormationA>,
) -> Res<Json<FormationDto>> {
    let maintenant = Utc::now();
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_attester_formation_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            q.attestation_le.unwrap_or(aujourdhui),
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/formations/{id}/opco`
async fn h_rh_opco_formation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OpcoFormationBody>,
) -> Res<Json<FormationDto>> {
    let maintenant = Utc::now();
    st.ent
        .rh_opco_formation_a(s.etablissement_id, s.user_id, &s.role, id, &b, maintenant)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/formations/{id}/annulation`
async fn h_rh_annuler_formation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let maintenant = Utc::now();
    st.ent
        .rh_annuler_formation_a(s.etablissement_id, s.user_id, &s.role, id, maintenant)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// `GET /rh/formations/plan/{annee}`
async fn h_rh_plan_formation_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(annee): Path<i32>,
) -> Res<Json<PlanFormationDto>> {
    st.ent
        .rh_plan_formation_a(s.etablissement_id, s.user_id, &s.role, annee)
        .await
        .map(Json)
        .map_err(map_db)
}
