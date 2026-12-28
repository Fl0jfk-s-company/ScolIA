//! Routes des stages : offres et candidatures, avenants, accueil au lycée, reprise de l'ancien module (socle 39,
//! lots ST1 et ST7). L'autorité est `ent-db`.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::Acteur;
use ent_types::edt_s2::JourFermeDto;
use ent_types::stages_accueil::*;
use ent_types::stages_avenants::*;
use ent_types::stages_offres::*;
use ent_types::stages_reprise::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/stages/offres", get(offres).post(deposer))
        .route("/stages/offres/{id}/decision", post(decider_offre))
        .route("/stages/offres/{id}/candidatures", post(candidater))
        .route("/stages/candidatures", get(candidatures))
        .route("/stages/candidatures/{id}", post(changer_candidature))
        .route("/stages/avenants", get(avenants))
        .route("/stages/dossiers/{id}/avenants", post(demander_avenant))
        .route("/stages/avenants/{id}/decision", post(decider_avenant))
        .route("/stages/avenants/{id}/signature", post(signer_avenant))
        .route("/stages/avenants/{id}/pdf", get(pdf_avenant))
        .route("/stages/accueils", get(accueils).post(accueillir))
        .route("/stages/accueils/{id}/retrait", post(retirer_accueil))
        .route(
            "/stages/reprise/analyse",
            post(analyser).layer(DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route(
            "/stages/reprise",
            post(reprendre).layer(DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route("/edt/mes-jours-de-stage", get(mes_jours))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn offres(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<OffreStageDto>>> {
    s.ent
        .offres_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deposer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DeposerOffreBody>,
) -> Res<Json<Uuid>> {
    s.ent
        .deposer_offre_stage_for_actor(&acteur(&se), b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decider_offre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderOffreBody>,
) -> Res<StatusCode> {
    s.ent
        .decider_offre_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn candidater(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CandidaterBody>,
) -> Res<Json<Uuid>> {
    s.ent
        .candidater_offre_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FiltreOffre {
    offre: Option<Uuid>,
}

async fn candidatures(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreOffre>,
) -> Res<Json<Vec<CandidatureStageDto>>> {
    s.ent
        .candidatures_stage_for_actor(&acteur(&se), f.offre)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn changer_candidature(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EtatCandidatureBody>,
) -> Res<StatusCode> {
    s.ent
        .changer_candidature_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FiltreDossier {
    stage: Option<Uuid>,
}

async fn avenants(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreDossier>,
) -> Res<Json<Vec<AvenantStageDto>>> {
    s.ent
        .avenants_stage_for_actor(&acteur(&se), f.stage)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander_avenant(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemanderAvenantBody>,
) -> Res<Json<Uuid>> {
    s.ent
        .demander_avenant_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decider_avenant(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderAvenantBody>,
) -> Res<StatusCode> {
    s.ent
        .decider_avenant_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn signer_avenant(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerAvenantBody>,
) -> Res<StatusCode> {
    s.ent
        .signer_avenant_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn pdf_avenant(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    s.ent
        .pdf_avenant_stage_for_actor(&acteur(&se), id)
        .await
        .map(|octets| {
            (
                [
                    (header::CONTENT_TYPE, "application/pdf"),
                    (
                        header::CONTENT_DISPOSITION,
                        "inline; filename=\"avenant.pdf\"",
                    ),
                    (header::CACHE_CONTROL, "private, no-store"),
                ],
                octets,
            )
        })
        .map_err(map_db)
}

async fn accueils(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<AccueilInterneDto>>> {
    s.ent
        .accueils_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn accueillir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AccueillirBody>,
) -> Res<Json<Uuid>> {
    s.ent
        .accueillir_stage_for_actor(&acteur(&se), b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_accueil(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .retirer_accueil_stage_for_actor(&acteur(&se), id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn analyser(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ExportAncienStages>,
) -> Res<Json<AnalyseRepriseDto>> {
    s.ent
        .analyser_reprise_stages_for_actor(&acteur(&se), &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reprendre(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AppliquerRepriseBody>,
) -> Res<Json<BilanRepriseDto>> {
    s.ent
        .appliquer_reprise_stages_for_actor(&acteur(&se), b)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn mes_jours(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<JourFermeDto>>> {
    s.ent
        .mes_jours_de_stage_for_actor(&acteur(&se), p.du, p.au)
        .await
        .map(Json)
        .map_err(map_db)
}
