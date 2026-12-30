//! Routes du planning de service (socle 6, lot P15a) : préfixe `/planning`. L'autorité est `ent-db`
//! (`personnels_planning.rs`) : droits `planning.gerer` / `planning.lire`, portée « moi » pour son propre planning
//! et ses échanges, cloisonnement par établissement, journal. Types : `ent_types::personnels_planning`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, NaiveTime};
use ent_types::personnels_planning::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/planning/postes", get(postes).post(creer_poste))
        .route("/planning/postes/{id}/fermeture", post(fermer_poste))
        .route("/planning/regles", get(regles).post(poser_regle))
        .route("/planning/regles/{id}/annulation", post(annuler_regle))
        .route("/planning/exceptions", post(poser_exception))
        .route(
            "/planning/exceptions/{id}/annulation",
            post(annuler_exception),
        )
        .route("/planning/jour", get(jour))
        .route("/planning/attendus", get(attendus))
        .route("/planning/moi", get(moi))
        .route("/planning/compteurs", get(compteurs))
        .route("/planning/echanges", get(echanges).post(demander_echange))
        .route(
            "/planning/echanges/{id}/acceptation",
            post(accepter_echange),
        )
        .route("/planning/echanges/{id}/refus", post(refuser_echange))
        .route("/planning/echanges/{id}/annulation", post(annuler_echange))
        .route("/planning/echanges/{id}/validation", post(valider_echange))
        .route("/planning/echanges/{id}/rejet", post(rejeter_echange))
}

async fn postes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<PosteDto>>> {
    s.ent
        .postes_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_poste(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerPosteBody>,
) -> Res<(StatusCode, Json<PosteDto>)> {
    s.ent
        .creer_poste_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|p| (StatusCode::CREATED, Json(p)))
        .map_err(map_db)
}

async fn fermer_poste(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FermerPosteBody>,
) -> Res<Json<PosteDto>> {
    s.ent
        .fermer_poste_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regles(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RegleSuivieDto>>> {
    s.ent
        .regles_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn poser_regle(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PoserRegleBody>,
) -> Res<(StatusCode, Json<RegleDto>)> {
    s.ent
        .poser_regle_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|r| (StatusCode::CREATED, Json(r)))
        .map_err(map_db)
}

async fn annuler_regle(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    b: Option<Json<FinRegleBody>>,
) -> Res<StatusCode> {
    let au = b.and_then(|Json(b)| b.au);
    s.ent
        .annuler_regle_for_actor(se.etablissement_id, se.user_id, &se.role, id, au)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// Corps facultatif : `au` = dernier jour tenu ; sans date, le cycle est annulé en entier.
#[derive(serde::Deserialize)]
struct FinRegleBody {
    au: Option<chrono::NaiveDate>,
}

async fn poser_exception(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PoserExceptionBody>,
) -> Res<(StatusCode, Json<Option<ExceptionDto>>)> {
    s.ent
        .poser_exception_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|e| (StatusCode::CREATED, Json(e)))
        .map_err(map_db)
}

async fn annuler_exception(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .annuler_exception_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct JourQuery {
    date: Option<NaiveDate>,
    heure: Option<NaiveTime>,
    #[serde(default)]
    maintenant: bool,
}

async fn jour(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<PlanningJourDto>> {
    s.ent
        .planning_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            q.date,
            q.heure,
            q.maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct PeriodeQuery {
    du: NaiveDate,
    au: NaiveDate,
}

async fn moi(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<PeriodeQuery>,
) -> Res<Json<Vec<ServiceJourDto>>> {
    s.ent
        .mon_planning_for_actor(se.etablissement_id, se.user_id, q.du, q.au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn compteurs(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<PeriodeQuery>,
) -> Res<Json<Vec<CompteurDto>>> {
    s.ent
        .compteurs_for_actor(se.etablissement_id, se.user_id, &se.role, q.du, q.au)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct EtatQuery {
    etat: Option<String>,
}

async fn echanges(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<EtatQuery>,
) -> Res<Json<Vec<EchangeDto>>> {
    s.ent
        .echanges_for_actor(se.etablissement_id, se.user_id, &se.role, q.etat.as_deref())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander_echange(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemanderEchangeBody>,
) -> Res<(StatusCode, Json<EchangeDto>)> {
    s.ent
        .demander_echange_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|e| (StatusCode::CREATED, Json(e)))
        .map_err(map_db)
}

async fn accepter_echange(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EchangeDto>> {
    s.ent
        .repondre_echange_for_actor(se.etablissement_id, se.user_id, id, true)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn refuser_echange(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EchangeDto>> {
    s.ent
        .repondre_echange_for_actor(se.etablissement_id, se.user_id, id, false)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_echange(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EchangeDto>> {
    s.ent
        .annuler_echange_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider_echange(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EchangeDto>> {
    s.ent
        .decider_echange_for_actor(se.etablissement_id, se.user_id, &se.role, id, true)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rejeter_echange(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EchangeDto>> {
    s.ent
        .decider_echange_for_actor(se.etablissement_id, se.user_id, &se.role, id, false)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct DateQuery {
    date: Option<NaiveDate>,
}

async fn attendus(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<DateQuery>,
) -> Res<Json<Vec<AttenduDto>>> {
    s.ent
        .attendus_for_actor(se.etablissement_id, se.user_id, &se.role, q.date)
        .await
        .map(Json)
        .map_err(map_db)
}
