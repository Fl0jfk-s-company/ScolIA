//! Socle 17, lots AN2b et AN6 : accord de l'auteur, délégation de validation, retrait pour erreur d'audience, budget
//! d'attention, lettre d'information, résumé hebdomadaire. Droits jugés par `ent-db`.

use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::publications::PublicationVue;
use ent_db::publications_an2b::{
    DelegationsValidation, ModifierEtRenvoyer, NouvelleDelegationValidation,
};
use ent_db::publications_an6::{AssemblerLettre, BudgetAttention, CandidatLettre};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (axum::http::StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/publications/{id}/modifier-et-renvoyer",
            post(modifier_et_renvoyer),
        )
        .route("/publications/{id}/accepter-modification", post(accepter))
        .route("/publications/accords-attendus", get(accords))
        .route("/publications/delegations", get(delegations).post(deleguer))
        .route("/publications/delegations/{id}", delete(revoquer))
        .route(
            "/publications/{id}/retirer-erreur-audience",
            post(retirer_erreur),
        )
        .route("/publications/{id}/budget", get(budget))
        .route("/publications/lettre/candidats", get(candidats))
        .route("/publications/lettre", post(assembler))
        .route(
            "/publications/mon-resume",
            get(mon_resume).merge(put(definir_resume)),
        )
}

#[derive(Deserialize)]
struct VersionBody {
    version: i32,
}

#[derive(Deserialize)]
struct MotifBody {
    motif: String,
}

#[derive(Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

#[derive(Serialize, Deserialize)]
struct ResumeBody {
    recevoir: bool,
}

async fn modifier_et_renvoyer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierEtRenvoyer>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_modifier_et_renvoyer_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn accepter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VersionBody>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_accepter_modification_for_actor(se.etablissement_id, se.user_id, id, b.version)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn accords(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<PublicationVue>>> {
    s.ent
        .pub_accords_attendus_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn delegations(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<DelegationsValidation>> {
    s.ent
        .pub_delegations_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deleguer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<NouvelleDelegationValidation>,
) -> Res<Json<()>> {
    s.ent
        .pub_deleguer_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn revoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<()>> {
    s.ent
        .pub_delegation_revoquer_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_erreur(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_retirer_selon_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b.motif,
            true,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn budget(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BudgetAttention>> {
    s.ent
        .pub_budget_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn candidats(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<CandidatLettre>>> {
    s.ent
        .pub_lettre_candidats_for_actor(se.etablissement_id, se.user_id, &se.role, p.du, p.au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn assembler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AssemblerLettre>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_lettre_assembler_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mon_resume(State(s): State<AppState>, se: EntSession) -> Res<Json<ResumeBody>> {
    let recevoir = s
        .ent
        .pub_resume_preference_for_actor(se.etablissement_id, se.user_id)
        .await
        .map_err(map_db)?;
    Ok(Json(ResumeBody { recevoir }))
}

async fn definir_resume(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ResumeBody>,
) -> Res<Json<()>> {
    s.ent
        .pub_resume_preference_definir_for_actor(se.etablissement_id, se.user_id, b.recevoir)
        .await
        .map(Json)
        .map_err(map_db)
}
