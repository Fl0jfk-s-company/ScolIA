//! Routes des **visites de suivi** des stages (socle 39, lot ST4). L'autorité est `ent-db` (`stages_visites.rs`).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::Acteur;
use ent_types::stages_visites::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/stages/visites", get(a_faire))
        .route(
            "/stages/dossiers/{id}/visites",
            get(visites).post(planifier),
        )
        .route(
            "/stages/dossiers/{id}/visites/{visite}/compte-rendu",
            post(compte_rendu),
        )
        .route(
            "/stages/dossiers/{id}/visites/{visite}/distance",
            post(remplacer),
        )
        .route(
            "/stages/dossiers/{id}/visites/{visite}/annulation",
            post(annuler),
        )
        .route("/stages/dossiers/{id}/accueil", post(accueil))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn a_faire(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<VisiteAFaireDto>>> {
    s.ent
        .visites_a_faire_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn visites(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<VisitesStageDto>> {
    s.ent
        .visites_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn planifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PlanifierVisiteStageBody>,
) -> Res<StatusCode> {
    s.ent
        .planifier_visite_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn compte_rendu(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, visite)): Path<(Uuid, Uuid)>,
    Json(b): Json<CompteRenduVisiteBody>,
) -> Res<StatusCode> {
    s.ent
        .compte_rendu_visite_stage_for_actor(&acteur(&se), id, visite, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn remplacer(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, visite)): Path<(Uuid, Uuid)>,
    Json(b): Json<RemplacerVisiteStageBody>,
) -> Res<StatusCode> {
    s.ent
        .remplacer_visite_stage_for_actor(&acteur(&se), id, visite, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, visite)): Path<(Uuid, Uuid)>,
    Json(b): Json<AnnulerVisiteStageBody>,
) -> Res<StatusCode> {
    s.ent
        .annuler_visite_stage_for_actor(&acteur(&se), id, visite, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn accueil(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AccueilStageDto>,
) -> Res<StatusCode> {
    s.ent
        .evaluer_accueil_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
