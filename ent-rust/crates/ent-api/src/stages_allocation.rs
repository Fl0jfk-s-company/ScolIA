//! Routes de l'**allocation de PFMP** en mode suivi (socle 39, lot ST6). L'autorité est `ent-db`
//! (`stages_allocation.rs`) : droits, règles et journal. Aucune route ne porte de coordonnée bancaire, aucune ne
//! transmet quoi que ce soit à ApLyPro.

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::Acteur;
use ent_types::stages_allocation::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/stages/allocation/baremes",
            get(baremes).post(ajouter_bareme),
        )
        .route("/stages/allocation", get(tableau))
        .route("/stages/allocation/export", get(exporter))
        .route("/stages/allocation/attributions", post(preparer))
        .route("/stages/allocation/attributions/{id}", get(dossier))
        .route(
            "/stages/allocation/attributions/{id}/validation",
            post(valider),
        )
        .route(
            "/stages/allocation/attributions/{id}/retrait",
            post(retirer),
        )
        .route(
            "/stages/allocation/attributions/{id}/autorisation",
            post(autorisation),
        )
        .route(
            "/stages/allocation/attributions/{id}/titulaire",
            post(titulaire),
        )
        .route("/stages/allocation/attributions/{id}/pieces", post(piece))
        .route(
            "/stages/allocation/attributions/{id}/pieces/{piece}/retrait",
            post(retirer_piece),
        )
        .route("/stages/allocation/periodes/{stage}/calcul", post(calculer))
        .route(
            "/stages/allocation/periodes/{stage}/controle",
            post(controler),
        )
        .route("/stages/allocation/periodes/{stage}/report", post(reporter))
        .route(
            "/stages/allocation/periodes/{stage}/versement",
            post(versement),
        )
        .route(
            "/stages/allocation/periodes/{stage}/comparaison",
            post(comparer),
        )
        .route("/stages/mes-allocations", get(mes_allocations))
        .route("/stages/mes-allocations/{id}/autorisation", post(autoriser))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

#[derive(Deserialize)]
struct Annee {
    annee: Option<i32>,
}

async fn baremes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<BaremeAllocationDto>>> {
    s.ent
        .baremes_allocation_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ajouter_bareme(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<NouveauBaremeBody>,
) -> Res<StatusCode> {
    s.ent
        .ajouter_bareme_allocation_for_actor(&acteur(&se), b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn tableau(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Annee>,
) -> Res<Json<TableauAllocationDto>> {
    s.ent
        .tableau_allocation_for_actor(&acteur(&se), q.annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn exporter(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Annee>,
) -> Res<Response> {
    let octets = s
        .ent
        .exporter_allocation_for_actor(&acteur(&se), q.annee)
        .await
        .map_err(map_db)?;
    let mut r = (StatusCode::OK, octets).into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"allocation-pfmp.csv\""),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    Ok(r)
}

async fn preparer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AttributionBody>,
) -> Res<Json<Uuid>> {
    s.ent
        .preparer_attribution_allocation_for_actor(&acteur(&se), b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierAllocationDto>> {
    s.ent
        .dossier_allocation_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .valider_attribution_allocation_for_actor(&acteur(&se), id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifAllocationBody>,
) -> Res<StatusCode> {
    s.ent
        .retirer_attribution_allocation_for_actor(&acteur(&se), id, &b.motif)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn autorisation(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AutorisationAllocationBody>,
) -> Res<StatusCode> {
    s.ent
        .autorisation_papier_allocation_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn titulaire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TitulaireAllocationBody>,
) -> Res<StatusCode> {
    s.ent
        .choisir_titulaire_allocation_for_actor(&acteur(&se), id, b.personne_id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn piece(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PieceAllocationBody>,
) -> Res<StatusCode> {
    s.ent
        .ajouter_piece_allocation_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer_piece(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, piece)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .retirer_piece_allocation_for_actor(&acteur(&se), id, piece)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn calculer(
    State(s): State<AppState>,
    se: EntSession,
    Path(stage): Path<Uuid>,
    Json(b): Json<CalculAllocationBody>,
) -> Res<StatusCode> {
    s.ent
        .calculer_allocation_for_actor(&acteur(&se), stage, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn controler(
    State(s): State<AppState>,
    se: EntSession,
    Path(stage): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .controler_allocation_for_actor(&acteur(&se), stage)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn reporter(
    State(s): State<AppState>,
    se: EntSession,
    Path(stage): Path<Uuid>,
    Json(b): Json<ReportAllocationBody>,
) -> Res<StatusCode> {
    s.ent
        .reporter_allocation_for_actor(&acteur(&se), stage, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn versement(
    State(s): State<AppState>,
    se: EntSession,
    Path(stage): Path<Uuid>,
    Json(b): Json<VersementAllocationBody>,
) -> Res<StatusCode> {
    s.ent
        .constater_versement_allocation_for_actor(&acteur(&se), stage, b.verse_le)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn comparer(
    State(s): State<AppState>,
    se: EntSession,
    Path(stage): Path<Uuid>,
    Json(b): Json<ComparaisonAllocationBody>,
) -> Res<StatusCode> {
    s.ent
        .comparer_allocation_for_actor(&acteur(&se), stage, b.montant_aplypro_centimes)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes_allocations(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<MesAllocationsDto>> {
    s.ent
        .mes_allocations_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn autoriser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .autoriser_mon_allocation_for_actor(&acteur(&se), id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
