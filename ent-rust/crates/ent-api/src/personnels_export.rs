//! Routes d'export CSV des personnels (socle 6, lot P9, PRS-113). Préfixe `/personnels/exports`. L'autorité est
//! `ent-db` (`personnels_export.rs`) : droits `personnels.gerer` et `services.gerer`, cloisonnement par établissement,
//! export tracé. Les fichiers sont servis en pièce jointe, jamais mis en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use ent_db::personnels_export::ExportCsv;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/personnels/exports/agents", get(agents))
        .route("/personnels/exports/services", get(services))
        .route("/personnels/exports/repartition", get(repartition))
        .route("/personnels/exports/missions-remunerees", get(missions))
        .route("/personnels/exports/controle/{piece}", get(controle))
}

#[derive(Deserialize)]
struct FiltreAgents {
    /// États séparés par des virgules : `prevu,actif,suspendu,parti`.
    #[serde(default)]
    etats: Option<String>,
}

#[derive(Deserialize)]
struct FiltreAnnee {
    annee_id: Uuid,
}

fn csv(e: ExportCsv) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", e.nom),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        e.contenu,
    )
}

async fn agents(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreAgents>,
) -> Res<impl IntoResponse> {
    let etats: Vec<String> = f
        .etats
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(str::to_string)
        .collect();
    s.ent
        .exporter_agents_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &etats,
        )
        .await
        .map(csv)
        .map_err(map_db)
}

async fn services(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<impl IntoResponse> {
    s.ent
        .exporter_services_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            f.annee_id,
        )
        .await
        .map(csv)
        .map_err(map_db)
}

async fn repartition(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<impl IntoResponse> {
    s.ent
        .exporter_repartition_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            f.annee_id,
        )
        .await
        .map(csv)
        .map_err(map_db)
}

async fn missions(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<impl IntoResponse> {
    s.ent
        .exporter_missions_remunerees_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            f.annee_id,
        )
        .await
        .map(csv)
        .map_err(map_db)
}

async fn controle(
    State(s): State<AppState>,
    session: EntSession,
    Path(piece): Path<String>,
) -> Res<impl IntoResponse> {
    s.ent
        .exporter_dossier_controle_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &piece,
        )
        .await
        .map(csv)
        .map_err(map_db)
}
