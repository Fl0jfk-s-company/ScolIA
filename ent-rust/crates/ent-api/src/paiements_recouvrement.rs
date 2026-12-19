//! Routes du recouvrement et des plans d'apurement (socle 25, lots P6a et P6b). Préfixes `/paiements/recouvrement` et
//! `/paiements/plans`. L'autorité est `ent-db` (`paiements_recouvrement.rs`, `paiements_plans.rs`) : toujours proposé jamais envoyé
//! seul, paliers 3 et 4 réservés à la direction, relances adressées aux seuls payeurs, plan signé par le payeur, droits de la
//! comptabilité (`facturation.gerer`), cloisonnement par établissement, journal. Types : `ent_types::paiements_recouvrement`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_recouvrement::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/recouvrement/dossiers", get(dossiers))
        .route("/paiements/recouvrement/balayage", post(balayage))
        .route("/paiements/recouvrement/mes-relances", get(mes_relances))
        .route("/paiements/recouvrement/relances/{id}/envoi", post(envoyer))
        .route("/paiements/recouvrement/relances/{id}/annulation", post(annuler))
        .route("/paiements/recouvrement/situations", get(situations).post(poser_situation))
        .route("/paiements/recouvrement/situations/{id}/fin", post(clore_situation))
        .route("/paiements/plans", get(plans).post(proposer_plan))
        .route("/paiements/plans/demande", post(demander_plan))
        .route("/paiements/plans/suivi", post(suivi))
        .route("/paiements/plans/{id}/signature/demarrage", post(demarrer))
        .route("/paiements/plans/{id}/signature", post(signer))
        .route("/paiements/plans/{id}/preuve", get(preuve))
        .route("/paiements/plans/{id}/refus", post(refus))
        .route("/paiements/plans/{id}/annulation", post(annulation))
        .route("/paiements/plans/{id}/revocation", post(revocation))
        .route("/paiements/plans/{id}/maintien", post(maintien))
}

#[derive(Deserialize)]
struct FiltreDossiers {
    foyer_id: Option<Uuid>,
    etat: Option<String>,
}

#[derive(Deserialize)]
struct FiltreFoyer {
    foyer_id: Uuid,
}

#[derive(Deserialize)]
struct FiltrePlans {
    foyer_id: Option<Uuid>,
    etat: Option<String>,
}

async fn dossiers(State(s): State<AppState>, se: EntSession, Query(f): Query<FiltreDossiers>) -> Res<Json<Vec<DossierRecouvrementDto>>> {
    s.ent.dossiers_recouvrement_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id, f.etat.as_deref()).await.map(Json).map_err(map_db)
}

async fn balayage(State(s): State<AppState>, se: EntSession) -> Res<Json<BalayageRelancesDto>> {
    s.ent.balayer_recouvrement_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn mes_relances(State(s): State<AppState>, se: EntSession) -> Res<Json<MesRelancesDto>> {
    s.ent.mes_relances_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn envoyer(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, body: Option<Json<MotifRecouvrementBody>>) -> Res<Json<RelanceParcoursDto>> {
    let m = body.map(|b| b.0).unwrap_or_default();
    s.ent.decider_relance_parcours_for_actor(se.etablissement_id, se.user_id, &se.role, id, true, m.motif.as_deref()).await.map(Json).map_err(map_db)
}

async fn annuler(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<MotifRecouvrementBody>) -> Res<Json<RelanceParcoursDto>> {
    s.ent.decider_relance_parcours_for_actor(se.etablissement_id, se.user_id, &se.role, id, false, b.motif.as_deref()).await.map(Json).map_err(map_db)
}

async fn situations(State(s): State<AppState>, se: EntSession, Query(f): Query<FiltreFoyer>) -> Res<Json<Vec<SituationDto>>> {
    s.ent.situations_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id).await.map(Json).map_err(map_db)
}

async fn poser_situation(State(s): State<AppState>, se: EntSession, Json(b): Json<PoserSituationBody>) -> Res<(StatusCode, Json<SituationDto>)> {
    s.ent.poser_situation_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn clore_situation(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, body: Option<Json<MotifRecouvrementBody>>) -> Res<Json<SituationDto>> {
    let m = body.map(|b| b.0).unwrap_or_default();
    s.ent.clore_situation_for_actor(se.etablissement_id, se.user_id, &se.role, id, m.motif.as_deref()).await.map(Json).map_err(map_db)
}

async fn plans(State(s): State<AppState>, se: EntSession, Query(f): Query<FiltrePlans>) -> Res<Json<Vec<PlanDto>>> {
    s.ent.plans_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id, f.etat.as_deref()).await.map(Json).map_err(map_db)
}

async fn proposer_plan(State(s): State<AppState>, se: EntSession, Json(b): Json<ProposerPlanBody>) -> Res<(StatusCode, Json<PlanDto>)> {
    s.ent.proposer_plan_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn demander_plan(State(s): State<AppState>, se: EntSession, Json(b): Json<DemanderPlanBody>) -> Res<(StatusCode, Json<PlanDto>)> {
    s.ent.demander_plan_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn suivi(State(s): State<AppState>, se: EntSession) -> Res<Json<BalayagePlansDto>> {
    s.ent.suivre_plans_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn demarrer(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<DefiSignatureDto>> {
    s.ent.demarrer_signature_plan_for_actor(se.etablissement_id, se.user_id, id).await.map(Json).map_err(map_db)
}

async fn signer(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<SignerBody>) -> Res<Json<PlanDto>> {
    let cred: ent_auth::PublicKeyCredential =
        serde_json::from_value(b.credential).map_err(|_| (StatusCode::BAD_REQUEST, "assertion de passkey invalide".to_string()))?;
    s.ent.signer_plan_for_actor(se.etablissement_id, se.user_id, &se.role, id, b.defi_id, &cred).await.map(Json).map_err(map_db)
}

async fn preuve(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<PreuveSignatureDto>> {
    s.ent.preuve_plan_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map(Json).map_err(map_db)
}

async fn decision(s: AppState, se: EntSession, id: Uuid, decision: &str, b: Option<Json<MotifRecouvrementBody>>) -> Res<Json<PlanDto>> {
    let m = b.map(|b| b.0).unwrap_or_default();
    s.ent.decider_plan_for_actor(se.etablissement_id, se.user_id, &se.role, id, decision, m.motif.as_deref()).await.map(Json).map_err(map_db)
}

async fn refus(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, b: Option<Json<MotifRecouvrementBody>>) -> Res<Json<PlanDto>> {
    decision(s, se, id, "refus", b).await
}

async fn annulation(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, b: Option<Json<MotifRecouvrementBody>>) -> Res<Json<PlanDto>> {
    decision(s, se, id, "annulation", b).await
}

async fn revocation(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, b: Option<Json<MotifRecouvrementBody>>) -> Res<Json<PlanDto>> {
    decision(s, se, id, "revocation", b).await
}

async fn maintien(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, b: Option<Json<MotifRecouvrementBody>>) -> Res<Json<PlanDto>> {
    decision(s, se, id, "maintien", b).await
}
