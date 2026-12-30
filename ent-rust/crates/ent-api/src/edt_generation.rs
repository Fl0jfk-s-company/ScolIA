//! Routes des lots T8b et T16 du socle 10 : générer ou réparer un emploi du temps (`edt.gerer`).
//!
//! L'autorité est `ent-db`. Le calcul part en tâche de fond ; la proposition arrive dans un nouveau brouillon.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::edt_generation::{GenerationEdt, ReglageCalcul};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/edt/versions/{id}/generer", post(generer))
        .route("/edt/calcul/reglage", get(reglage_lire).put(reglage_ecrire))
        .route("/edt/generations", get(lister))
        .route("/edt/generations/{id}", get(lire))
}

#[derive(Debug, Deserialize)]
struct GenererBody {
    /// `completer`, `recalculer` ou `reparer`.
    mode: String,
    #[serde(default)]
    graine: Option<i64>,
}

async fn generer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<GenererBody>,
) -> Res<(StatusCode, Json<GenerationEdt>)> {
    let a = acteur(&session);
    let g = s
        .ent
        .edt_generation_demander(&a, id, &b.mode, b.graine)
        .await
        .map_err(map_db)?;
    let (ent, etab, role, generation) =
        (s.ent.clone(), a.etablissement_id, a.role.to_string(), g.id);
    tokio::spawn(async move {
        if let Err(e) = ent.edt_generation_executer(etab, &role, generation).await {
            tracing::error!(erreur = %e, %generation, "génération de l'emploi du temps échouée");
        }
    });
    Ok((StatusCode::ACCEPTED, Json(g)))
}

#[derive(Debug, Deserialize)]
struct ListeQuery {
    annee_id: Uuid,
}

async fn lister(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ListeQuery>,
) -> Res<Json<Vec<GenerationEdt>>> {
    Ok(Json(
        s.ent
            .edt_generations(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn lire(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<GenerationEdt>> {
    Ok(Json(
        s.ent
            .edt_generation(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn reglage_lire(State(s): State<AppState>, session: EntSession) -> Res<Json<ReglageCalcul>> {
    Ok(Json(
        s.ent
            .edt_calcul_reglage(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn reglage_ecrire(
    State(s): State<AppState>,
    session: EntSession,
    Json(r): Json<ReglageCalcul>,
) -> Res<Json<ReglageCalcul>> {
    Ok(Json(
        s.ent
            .edt_calcul_reglage_ecrire(&acteur(&session), r)
            .await
            .map_err(map_db)?,
    ))
}
