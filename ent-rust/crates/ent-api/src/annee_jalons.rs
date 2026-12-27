//! Calendrier de l'année : routes JSON ; les droits sont tenus par `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::Acteur;
use ent_types::annee_jalons::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/annee/jalons", get(lister).post(creer))
        .route("/annee/jalons/modeles", get(modeles))
        .route("/annee/jalons/appliquer", post(appliquer))
        .route("/annee/jalons/reconduire", post(reconduire))
        .route("/annee/jalons/{id}", put(modifier))
        .route("/annee/jalons/{id}/fait", post(fait))
        .route("/annee/jalons/{id}/rouvrir", post(rouvrir))
        .route("/annee/jalons/{id}/etapes/{rang}/fait", post(etape))
}

fn acteur(s: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: s.etablissement_id,
        user_id: s.user_id,
        role: &s.role,
    }
}

#[derive(Deserialize)]
struct Annee {
    annee: Option<Uuid>,
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Annee>,
) -> Res<CalendrierAnneeDto> {
    s.ent
        .jalons_for_actor(&acteur(&se), q.annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modeles(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Annee>,
) -> Res<Vec<ModeleJalonDto>> {
    let annee = q.annee.ok_or((
        StatusCode::UNPROCESSABLE_ENTITY,
        "année manquante".to_string(),
    ))?;
    s.ent
        .jalons_modeles_for_actor(&acteur(&se), annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn appliquer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AppliquerJalonsBody>,
) -> Res<CalendrierAnneeDto> {
    s.ent
        .jalons_appliquer_for_actor(&acteur(&se), &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<JalonBody>,
) -> Res<CalendrierAnneeDto> {
    s.ent
        .jalon_creer_for_actor(&acteur(&se), &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<JalonBody>,
) -> Res<CalendrierAnneeDto> {
    s.ent
        .jalon_modifier_for_actor(&acteur(&se), id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fait(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<CalendrierAnneeDto> {
    s.ent
        .jalon_fait_for_actor(&acteur(&se), id, None, true)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<CalendrierAnneeDto> {
    s.ent
        .jalon_fait_for_actor(&acteur(&se), id, None, false)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn etape(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, rang)): Path<(Uuid, i32)>,
    Json(b): Json<FaitBody>,
) -> Res<CalendrierAnneeDto> {
    s.ent
        .jalon_fait_for_actor(&acteur(&se), id, Some(rang), b.fait)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reconduire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReconduireBody>,
) -> Res<CalendrierAnneeDto> {
    s.ent
        .jalons_reconduire_for_actor(&acteur(&se), &b)
        .await
        .map(Json)
        .map_err(map_db)
}
