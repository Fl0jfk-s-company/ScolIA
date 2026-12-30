//! Socle 31 : routes `/regles` (règles de l'établissement). Droits `automatismes.lire`, `.creer`, `.valider`, vérifiés par
//! le service. Une règle reste sans effet tant qu'une seconde personne ne l'a pas validée.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_types::regles::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;
const FAIT: StatusCode = StatusCode::NO_CONTENT;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/regles", get(page).post(creer))
        .route("/regles/gel", post(geler).delete(degeler))
        .route("/regles/gel/retenus/{action}", axum::routing::post(retenus))
        .route("/regles/bilan", get(bilan))
        .route("/regles/taches/{afaire}/retour", post(retour))
        .route("/regles/controles", get(controles))
        .route("/regles/controles/{code}/activer", post(activer))
        .route("/regles/controles/{code}/desactiver", post(desactiver))
        .route("/regles/anomalies/{id}/prendre", post(prendre))
        .route("/regles/anomalies/{id}/ignorer", post(ignorer))
        .route("/regles/vigilance", post(vigilance))
        .route("/regles/vigilance/{eleve}/vu", post(vu))
        .route("/regles/versions/{v}/simulation", get(simuler))
        .route("/regles/versions/{v}/valider", post(valider))
        .route("/regles/versions/{v}/suspendre", post(suspendre))
        .route("/regles/versions/{v}/reprendre", post(reprendre))
        .route("/regles/{id}", delete(archiver))
        .route("/regles/{id}/journal", get(journal))
        .route("/regles/{id}/exclusions", get(exclusions).post(exclure))
        .route("/regles/{id}/exclusions/{eleve}", delete(reintegrer))
}

async fn page(State(s): State<AppState>, se: EntSession) -> Res<Json<PageReglesDto>> {
    s.ent
        .regles_page(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn bilan(State(s): State<AppState>, se: EntSession) -> Res<Json<BilanReglesDto>> {
    s.ent
        .regles_bilan(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retour(
    State(s): State<AppState>,
    se: EntSession,
    Path(afaire): Path<Uuid>,
    Json(b): Json<RetourRegleBody>,
) -> Res<StatusCode> {
    s.ent
        .regle_retour(se.etablissement_id, se.user_id, &se.role, afaire, &b)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<NouvelleRegleBody>,
) -> Res<StatusCode> {
    s.ent
        .regle_depuis_recette(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn simuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(v): Path<Uuid>,
) -> Res<Json<SimulationRegleDto>> {
    s.ent
        .regle_simuler(se.etablissement_id, se.user_id, &se.role, v)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(v): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .valider_version_for_actor(se.etablissement_id, se.user_id, &se.role, v)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn suspendre(
    State(s): State<AppState>,
    se: EntSession,
    Path(v): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .regle_suspendre(se.etablissement_id, se.user_id, &se.role, v, true)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn reprendre(
    State(s): State<AppState>,
    se: EntSession,
    Path(v): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .regle_suspendre(se.etablissement_id, se.user_id, &se.role, v, false)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn archiver(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .regle_archiver(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn journal(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ExecutionRegleDto>>> {
    s.ent
        .regle_journal(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn exclusions(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ExclusionRegleDto>>> {
    s.ent
        .regle_exclusions(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn exclure(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ExclureEleveBody>,
) -> Res<StatusCode> {
    s.ent
        .regle_exclure(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.eleve_id,
            b.jusqu_au,
            true,
        )
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn reintegrer(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .regle_exclure(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            eleve,
            None,
            false,
        )
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn geler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<GelReglesBody>,
) -> Res<StatusCode> {
    s.ent
        .regles_geler(se.etablissement_id, se.user_id, &se.role, Some(&b))
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn retenus(
    State(s): State<AppState>,
    se: EntSession,
    Path(action): Path<String>,
) -> Res<StatusCode> {
    let liberer = match action.as_str() {
        "liberer" => true,
        "abandonner" => false,
        _ => return Err((StatusCode::NOT_FOUND, "action inconnue".into())),
    };
    s.ent
        .regles_envois_retenus(se.etablissement_id, se.user_id, &se.role, liberer)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn degeler(State(s): State<AppState>, se: EntSession) -> Res<StatusCode> {
    s.ent
        .regles_geler(se.etablissement_id, se.user_id, &se.role, None)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn controles(State(s): State<AppState>, se: EntSession) -> Res<Json<PageControlesDto>> {
    s.ent
        .controles_page(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn activer(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
) -> Res<StatusCode> {
    s.ent
        .controle_activer(se.etablissement_id, se.user_id, &se.role, &code, true)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn desactiver(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
) -> Res<StatusCode> {
    s.ent
        .controle_activer(se.etablissement_id, se.user_id, &se.role, &code, false)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn prendre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .anomalie_prendre(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn ignorer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<IgnorerAnomalieBody>,
) -> Res<StatusCode> {
    s.ent
        .anomalie_ignorer(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn vigilance(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglerVigilanceBody>,
) -> Res<StatusCode> {
    s.ent
        .vigilance_regler(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}

async fn vu(State(s): State<AppState>, se: EntSession, Path(eleve): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .vigilance_vu(se.etablissement_id, se.user_id, &se.role, eleve)
        .await
        .map(|_| FAIT)
        .map_err(map_db)
}
