//! Routes de la maquette, de la dotation et des exports de structure (socle 5, lots S10 et S11). Droits et
//! validations dans `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use base64::Engine as _;
use ent_db::maquette::{DotationSaisie, MaquetteSaisie, TableauHeures};
use ent_types::structure_previsions::{
    CombinaisonsDemandeDto, CombinaisonsDto, ScenarioSaisieDto, ScenariosDto,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/structure/heures", get(tableau))
        .route("/structure/maquette", post(definir))
        .route("/structure/maquette/{id}", delete(retirer))
        .route("/structure/dotation", post(doter))
        .route("/structure/dotation/{id}/annuler", post(annuler))
        .route("/structure/exports/{quoi}", get(exporter))
        .route("/structure/combinaisons", post(combinaisons))
        .route("/structure/scenarios", get(scenarios).post(creer_scenario))
        .route(
            "/structure/scenarios/{id}",
            put(remplacer_scenario).delete(supprimer_scenario),
        )
        .route("/structure/scenarios/{id}/retenir", post(retenir_scenario))
        .route("/structure/scenarios/{id}/presentation", get(presentation))
        .route(
            "/structure/scenarios/{id}/seances/{seance}",
            post(inscrire_scenario),
        )
}

#[derive(Debug, Deserialize)]
struct Annee {
    annee_id: Uuid,
}

async fn tableau(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<TableauHeures>> {
    Ok(Json(
        s.ent
            .structure_heures(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn definir(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<MaquetteSaisie>,
) -> Res<StatusCode> {
    s.ent
        .structure_maquette_definir(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_maquette_retirer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn doter(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<DotationSaisie>,
) -> Res<StatusCode> {
    s.ent
        .structure_dotation_ajouter(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_dotation_annuler(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize)]
struct Export {
    nom: String,
    contenu: String,
}

async fn exporter(
    State(s): State<AppState>,
    session: EntSession,
    Path(quoi): Path<String>,
    Query(q): Query<Annee>,
) -> Res<Json<Export>> {
    let contenu = s
        .ent
        .structure_export_csv(&acteur(&session), q.annee_id, &quoi)
        .await
        .map_err(map_db)?;
    Ok(Json(Export {
        nom: format!("structure-{quoi}.csv"),
        contenu,
    }))
}

async fn combinaisons(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CombinaisonsDemandeDto>,
) -> Res<Json<CombinaisonsDto>> {
    Ok(Json(
        s.ent
            .structure_combinaisons(&acteur(&session), &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn scenarios(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<ScenariosDto>> {
    Ok(Json(
        s.ent
            .structure_scenarios(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_scenario(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ScenarioSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .structure_scenario_enregistrer(&acteur(&session), None, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remplacer_scenario(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ScenarioSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .structure_scenario_enregistrer(&acteur(&session), Some(id), &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct Retenue {
    #[serde(default)]
    presente_le: Option<chrono::NaiveDate>,
}

async fn retenir_scenario(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Retenue>,
) -> Res<StatusCode> {
    s.ent
        .structure_scenario_retenir(&acteur(&session), id, b.presente_le)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn supprimer_scenario(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_scenario_supprimer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize)]
struct Presentation {
    nom: String,
    pdf_base64: String,
}

async fn presentation(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Presentation>> {
    let pdf = s
        .ent
        .structure_scenario_presentation(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(Json(Presentation {
        nom: "structure-previsionnelle.pdf".to_string(),
        pdf_base64: base64::engine::general_purpose::STANDARD.encode(pdf),
    }))
}

async fn inscrire_scenario(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, seance)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .structure_scenario_inscrire(&acteur(&session), id, seance)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
