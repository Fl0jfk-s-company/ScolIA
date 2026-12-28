//! Routes du lot ST8 des stages (socle 39) : paquet d'une période (3e, seconde), rapport et oral, conventions signées
//! ailleurs, immersion d'élèves extérieurs. L'autorité est `ent-db` (`stages_college.rs`). Toutes exigent une session.

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::Acteur;
use ent_types::stages_college::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Un PDF de 10 Mio encodé en base64, plus l'enveloppe JSON.
const CORPS_PDF: usize = 15 * 1024 * 1024;
/// Un lot de conventions (30 Mio de base64), plus l'enveloppe JSON.
const CORPS_LOT: usize = 32 * 1024 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/stages/paquets/{periode}", get(paquet))
        .route("/stages/paquets/{periode}/ouverture", post(ouvrir))
        .route("/stages/paquets/{periode}/relances", post(relancer))
        .route("/stages/mes-rapports", get(mes_rapports))
        .route(
            "/stages/dossiers/{id}/rapport",
            get(rapport)
                .post(deposer)
                .layer(DefaultBodyLimit::max(CORPS_PDF)),
        )
        .route("/stages/dossiers/{id}/rapport/pdf", get(rapport_pdf))
        .route("/stages/dossiers/{id}/rapport/avis", post(avis))
        .route("/stages/dossiers/{id}/oral", post(oral))
        .route(
            "/stages/imports",
            get(imports)
                .post(importer)
                .layer(DefaultBodyLimit::max(CORPS_LOT)),
        )
        .route("/stages/imports/{id}/pdf", get(import_pdf))
        .route("/stages/imports/{id}/confirmation", post(confirmer))
        .route("/stages/imports/{id}/rejet", post(rejeter))
        .route("/stages/immersions", get(immersions).post(creer_immersion))
        .route(
            "/stages/immersions/{id}/convention",
            post(convention_immersion).layer(DefaultBodyLimit::max(CORPS_PDF)),
        )
        .route("/stages/immersions/{id}/convention/pdf", get(immersion_pdf))
        .route("/stages/immersions/{id}/presences", post(presence))
        .route(
            "/stages/immersions/{id}/annulation",
            post(annuler_immersion),
        )
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

fn pdf(octets: Vec<u8>, nom: &'static str) -> Response {
    let mut r = octets.into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static(nom));
    r
}

async fn paquet(
    State(s): State<AppState>,
    se: EntSession,
    Path(p): Path<Uuid>,
) -> Res<Json<PaquetDto>> {
    s.ent
        .paquet_stage_for_actor(&acteur(&se), p)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(p): Path<Uuid>,
) -> Res<Json<OuvertureLotDto>> {
    s.ent
        .ouvrir_paquet_stage_for_actor(&acteur(&se), p)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(p): Path<Uuid>,
) -> Res<Json<RelancesPaquetDto>> {
    s.ent
        .relancer_paquet_stage_for_actor(&acteur(&se), p)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_rapports(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RapportOralDto>>> {
    s.ent
        .mes_rapports_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rapport(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RapportOralDto>> {
    s.ent
        .rapport_oral_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deposer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerRapportBody>,
) -> Res<StatusCode> {
    s.ent
        .deposer_rapport_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn rapport_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    s.ent
        .pdf_rapport_stage_for_actor(&acteur(&se), id)
        .await
        .map(|o| pdf(o, "attachment; filename=\"rapport-de-stage.pdf\""))
        .map_err(map_db)
}

async fn avis(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AvisRapportBody>,
) -> Res<StatusCode> {
    s.ent
        .avis_rapport_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn oral(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OralStageDto>,
) -> Res<StatusCode> {
    s.ent
        .planifier_oral_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn imports(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ImportConventionDto>>> {
    s.ent
        .imports_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn importer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ImporterConventionsBody>,
) -> Res<Json<Vec<ResultatImportDto>>> {
    s.ent
        .importer_conventions_stage_for_actor(&acteur(&se), b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn import_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    s.ent
        .pdf_import_stage_for_actor(&acteur(&se), id)
        .await
        .map(|o| pdf(o, "attachment; filename=\"convention-importee.pdf\""))
        .map_err(map_db)
}

async fn confirmer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmerImportBody>,
) -> Res<Json<ImportConventionDto>> {
    s.ent
        .confirmer_import_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rejeter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RejeterImportBody>,
) -> Res<StatusCode> {
    s.ent
        .rejeter_import_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn immersions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ImmersionDto>>> {
    s.ent
        .immersions_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_immersion(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerImmersionBody>,
) -> Res<Json<ImmersionDto>> {
    s.ent
        .creer_immersion_stage_for_actor(&acteur(&se), b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn convention_immersion(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConventionImmersionBody>,
) -> Res<Json<ImmersionDto>> {
    s.ent
        .convention_immersion_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn immersion_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    s.ent
        .pdf_immersion_stage_for_actor(&acteur(&se), id)
        .await
        .map(|o| pdf(o, "attachment; filename=\"convention-immersion.pdf\""))
        .map_err(map_db)
}

async fn presence(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PresenceImmersionBody>,
) -> Res<StatusCode> {
    s.ent
        .presence_immersion_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn annuler_immersion(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerImmersionBody>,
) -> Res<StatusCode> {
    s.ent
        .annuler_immersion_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
