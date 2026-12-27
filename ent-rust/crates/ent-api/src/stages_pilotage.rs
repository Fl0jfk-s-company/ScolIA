//! Routes du **pilotage** des stages (socle 39, lot ST11) : tableau, export, historique et relance des organismes,
//! journal de recherche. L'autorité est `ent-db` (`stages_pilotage.rs`).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::Acteur;
use ent_types::stages_pilotage::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/stages/pilotage", get(tableau))
        .route("/stages/pilotage/export.csv", get(export))
        .route("/stages/pilotage/organismes", get(historique))
        .route("/stages/pilotage/emploi-du-temps", get(impact_edt))
        .route(
            "/stages/organismes/{id}/sollicitations",
            get(sollicitations).post(solliciter),
        )
        .route("/stages/sollicitations/{id}/reponse", post(repondre))
        .route("/stages/recherche/mes-eleves", get(mes_eleves))
        .route("/stages/recherche/{eleve}", get(journal).post(noter))
        .route(
            "/stages/recherche/{eleve}/{demarche}/resultat",
            post(resultat),
        )
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn tableau(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltrePilotageStages>,
) -> Res<Json<PilotageStagesDto>> {
    s.ent
        .pilotage_stages_for_actor(&acteur(&se), &f)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn export(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltrePilotageStages>,
) -> Res<impl IntoResponse> {
    s.ent
        .export_pilotage_stages_for_actor(&acteur(&se), &f)
        .await
        .map(|octets| {
            (
                [
                    (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                    (
                        header::CONTENT_DISPOSITION,
                        "attachment; filename=\"stages-pilotage.csv\"",
                    ),
                    (header::CACHE_CONTROL, "private, no-store"),
                ],
                octets,
            )
        })
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FiltreOrganismes {
    code_postal: Option<String>,
}

async fn historique(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreOrganismes>,
) -> Res<Json<Vec<HistoriqueOrganismeDto>>> {
    s.ent
        .historique_organismes_stage_for_actor(&acteur(&se), f.code_postal.as_deref())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn sollicitations(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SollicitationDto>>> {
    s.ent
        .sollicitations_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn solliciter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SolliciterBody>,
) -> Res<Json<bool>> {
    s.ent
        .solliciter_organisme_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn repondre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponseSollicitationBody>,
) -> Res<StatusCode> {
    s.ent
        .repondre_sollicitation_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes_eleves(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<EleveRechercheDto>>> {
    s.ent
        .mes_eleves_recherche_stage_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn journal(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<JournalRechercheDto>> {
    s.ent
        .journal_recherche_stage_for_actor(&acteur(&se), eleve)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn noter(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<NoterDemarcheBody>,
) -> Res<StatusCode> {
    s.ent
        .noter_demarche_stage_for_actor(&acteur(&se), eleve, b)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn resultat(
    State(s): State<AppState>,
    se: EntSession,
    Path((eleve, demarche)): Path<(Uuid, Uuid)>,
    Json(b): Json<ResultatDemarcheBody>,
) -> Res<StatusCode> {
    s.ent
        .resultat_demarche_stage_for_actor(&acteur(&se), eleve, demarche, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn impact_edt(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreImpactEdtStages>,
) -> Res<Json<ImpactEdtStagesDto>> {
    s.ent
        .impact_edt_stages_for_actor(&acteur(&se), &f)
        .await
        .map(Json)
        .map_err(map_db)
}
