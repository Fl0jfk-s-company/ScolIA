//! Routes `/materiel/pilotage/*` du socle 44 (RM10, RM12). Aucune règle ici : voir `ent-db/src/materiel_pilotage.rs`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::materiel_pilotage::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/materiel/pilotage/indicateurs", get(indicateurs))
        .route("/materiel/pilotage/cfc", get(cfc))
        .route("/materiel/pilotage/cfc/reglage", post(cfc_reglage))
        .route("/materiel/pilotage/cfc/periodes", post(periode_creer))
        .route("/materiel/pilotage/cfc/periodes/{id}/export", get(export))
        .route("/materiel/pilotage/cfc/mes-oeuvres", get(mes_oeuvres))
        .route("/materiel/pilotage/cfc/lignes", post(ligne_ajouter))
        .route(
            "/materiel/pilotage/cfc/lignes/{id}/retirer",
            post(ligne_retirer),
        )
        .route("/materiel/pilotage/donnees", get(donnees))
        .route("/materiel/pilotage/purge", get(purge_apercu).post(purger))
        .route(
            "/materiel/pilotage/conservation",
            get(conservation).post(conservation_regler),
        )
        .route("/materiel/pilotage/consultations", get(consultations))
}

macro_rules! ok {
    ($e:expr) => {
        Ok(Json($e.await.map_err(map_db)?))
    };
}

#[derive(Debug, Deserialize)]
struct Sujet {
    compte: Option<Uuid>,
    eleve: Option<Uuid>,
}

async fn indicateurs(State(s): State<AppState>, session: EntSession) -> Res<Json<IndicateursDto>> {
    ok!(s.ent.materiel_pilotage_indicateurs(&acteur(&session)))
}

async fn cfc(State(s): State<AppState>, session: EntSession) -> Res<Json<CfcTableauDto>> {
    ok!(s.ent.materiel_pilotage_cfc(&acteur(&session)))
}

async fn cfc_reglage(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CfcReglageDto>,
) -> Res<Json<CfcReglageDto>> {
    ok!(s.ent.materiel_pilotage_cfc_reglage(&acteur(&session), b))
}

async fn periode_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CfcPeriodeSaisieDto>,
) -> Res<Json<CfcPeriodeDto>> {
    ok!(s
        .ent
        .materiel_pilotage_cfc_periode_creer(&acteur(&session), b))
}

async fn export(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CfcExportDto>> {
    ok!(s.ent.materiel_pilotage_cfc_export(&acteur(&session), id))
}

async fn mes_oeuvres(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<CfcMesOeuvresDto>> {
    ok!(s.ent.materiel_pilotage_cfc_mes_oeuvres(&acteur(&session)))
}

async fn ligne_ajouter(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CfcLigneSaisieDto>,
) -> Res<Json<Uuid>> {
    ok!(s
        .ent
        .materiel_pilotage_cfc_ligne_ajouter(&acteur(&session), b))
}

async fn ligne_retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<()>> {
    ok!(s
        .ent
        .materiel_pilotage_cfc_ligne_retirer(&acteur(&session), id))
}

async fn donnees(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<Sujet>,
) -> Res<Json<DonneesPersonneDto>> {
    ok!(s
        .ent
        .materiel_pilotage_donnees(&acteur(&session), q.compte, q.eleve))
}

async fn purge_apercu(State(s): State<AppState>, session: EntSession) -> Res<Json<PurgeDto>> {
    ok!(s.ent.materiel_pilotage_purge_apercu(&acteur(&session)))
}

async fn purger(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<PurgeConfirmationDto>,
) -> Res<Json<PurgeDto>> {
    ok!(s.ent.materiel_pilotage_purger(&acteur(&session), b))
}

async fn conservation(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<ConservationEtatDto>> {
    ok!(s.ent.materiel_pilotage_conservation(&acteur(&session)))
}

async fn conservation_regler(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ConservationDto>,
) -> Res<Json<ConservationEtatDto>> {
    ok!(s
        .ent
        .materiel_pilotage_conservation_regler(&acteur(&session), b))
}

async fn consultations(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ConsultationDto>>> {
    ok!(s.ent.materiel_pilotage_consultations(&acteur(&session)))
}
