//! Socle 9, lots X2c, X7 et X17 : historique des imports, contrôle avant export, registre et annuaire OneRoster.
//! L'autorité est `ent-db` (`echanges_ecrans.rs`).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::echanges_ecrans::{
    AnnulationImportDto, EcartImportDto, ExportTraceDto, ImportAgendaBody, LotImportResumeDto,
    PreControleExportDto, RapportImportAgendaDto, RetourBanqueBody, RetourBanqueDto,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{map_db, tracer_acces};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/imports", get(historique))
        .route("/banque/retours", post(retour_banque))
        .route("/imports/agenda", post(importer_agenda))
        .route("/imports/{id}/ecarts", get(ecarts).post(noter_ecarts))
        .route("/imports/{id}/defaire", post(defaire))
        .route("/exports/pre-controle", get(pre_controle))
        .route("/exports/registre", get(registre))
        .route("/exports/oneroster.zip", get(oneroster))
        .route("/exports/sds.zip", get(sds))
        .route("/exports/apple.zip", get(apple))
        .route("/exports/reversibilite/{partie}", get(reversibilite))
}

async fn historique(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<LotImportResumeDto>>> {
    s.ent
        .imports_historique_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FiltreClasse {
    classe: Option<String>,
}

async fn pre_controle(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<FiltreClasse>,
) -> Res<Json<PreControleExportDto>> {
    s.ent
        .exports_precontrole_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.classe.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn registre(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ExportTraceDto>>> {
    s.ent
        .exports_registre_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn oneroster(State(s): State<AppState>, session: EntSession) -> Res<impl IntoResponse> {
    let octets = s
        .ent
        .exports_oneroster_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    // Fichier nominatif : tracé au journal des accès sensibles, comme les autres exports.
    tracer_acces(&s, &session, "export", "oneroster", "Annuaire OneRoster").await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"oneroster.zip\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        octets,
    ))
}

async fn sds(State(s): State<AppState>, session: EntSession) -> Res<impl IntoResponse> {
    let octets = s
        .ent
        .exports_sds_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    tracer_acces(
        &s,
        &session,
        "export",
        "sds",
        "Annuaire Microsoft School Data Sync",
    )
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"sds.zip\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        octets,
    ))
}

async fn defaire(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AnnulationImportDto>> {
    s.ent
        .annuler_import_applique_a(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retour_banque(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RetourBanqueBody>,
) -> Res<Json<RetourBanqueDto>> {
    s.ent
        .banque_traiter_retour_a(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b.contenu,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn importer_agenda(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ImportAgendaBody>,
) -> Res<Json<RapportImportAgendaDto>> {
    s.ent
        .agenda_importer_ics_a(session.etablissement_id, session.user_id, &session.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ecarts(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EcartImportDto>>> {
    s.ent
        .imports_ecarts_a(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn noter_ecarts(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<i64>> {
    s.ent
        .imports_ecarts_noter_a(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn apple(State(s): State<AppState>, session: EntSession) -> Res<impl IntoResponse> {
    let octets = s
        .ent
        .exports_apple_a(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(map_db)?;
    tracer_acces(
        &s,
        &session,
        "export",
        "apple",
        "Annuaire Apple School Manager",
    )
    .await?;
    Ok(archive(octets, "apple-school-manager.zip"))
}

fn archive(octets: Vec<u8>, nom: &str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        octets,
    )
}

/// Une partie du paquet de réversibilité (`eleves`, `finances`…), en ZIP ; jamais conservé.
async fn reversibilite(
    State(s): State<AppState>,
    session: EntSession,
    Path(partie): Path<String>,
) -> Res<impl IntoResponse> {
    let octets = s
        .ent
        .reversibilite_zip_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &partie,
            chrono::Utc::now(),
        )
        .await
        .map_err(map_db)?;
    tracer_acces(
        &s,
        &session,
        "export",
        "reversibilite",
        "Paquet de réversibilité",
    )
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"reversibilite-{partie}.zip\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        octets,
    ))
}
