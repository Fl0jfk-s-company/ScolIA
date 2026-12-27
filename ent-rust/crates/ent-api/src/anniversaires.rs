//! Anniversaires : routes JSON, les droits sont tenus par `ent-db`. Réponses jamais gardées en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::map_response;
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_types::anniversaires::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/anniversaires", get(lister))
        .route(
            "/anniversaires/moi",
            get(moi).put(regler_moi).delete(effacer_moi),
        )
        .route(
            "/anniversaires/agents/{id}",
            put(regler_agent).delete(effacer_agent),
        )
        .route("/anniversaires/agents/import", post(importer))
        .route(
            "/anniversaires/retraits/eleves/{id}",
            get(retrait_eleve).put(masquer_eleve).delete(montrer_eleve),
        )
        .route(
            "/anniversaires/retraits/agents/{id}",
            get(retrait_agent).put(masquer_agent).delete(montrer_agent),
        )
        .layer(map_response(sans_cache))
}

async fn sans_cache(mut r: Response) -> Response {
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

#[derive(Deserialize)]
struct Periode {
    du: Option<NaiveDate>,
    jours: Option<u32>,
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<AnniversairesDto> {
    s.ent
        .anniversaires_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            p.du,
            p.jours.unwrap_or(7),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn moi(State(s): State<AppState>, se: EntSession) -> Res<MonAnniversaireDto> {
    s.ent
        .mon_anniversaire_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler(
    s: AppState,
    se: EntSession,
    agent: Option<Uuid>,
    date: Option<JourMoisBody>,
) -> Res<MonAnniversaireDto> {
    s.ent
        .regler_anniversaire_for_actor(se.etablissement_id, se.user_id, &se.role, agent, date)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler_moi(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<JourMoisBody>,
) -> Res<MonAnniversaireDto> {
    regler(s, se, None, Some(b)).await
}

async fn effacer_moi(State(s): State<AppState>, se: EntSession) -> Res<MonAnniversaireDto> {
    regler(s, se, None, None).await
}

async fn regler_agent(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<JourMoisBody>,
) -> Res<MonAnniversaireDto> {
    regler(s, se, Some(id), Some(b)).await
}

async fn effacer_agent(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<MonAnniversaireDto> {
    regler(s, se, Some(id), None).await
}

async fn importer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ImportAnniversairesBody>,
) -> Res<ImportAnniversairesResultat> {
    s.ent
        .importer_anniversaires_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retrait(
    s: AppState,
    se: EntSession,
    eleve: bool,
    id: Uuid,
    retirer: Option<bool>,
) -> Res<RetraitAnniversaireDto> {
    s.ent
        .retrait_anniversaire_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            eleve,
            id,
            retirer,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retrait_eleve(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<RetraitAnniversaireDto> {
    retrait(s, se, true, id, None).await
}

async fn masquer_eleve(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<RetraitAnniversaireDto> {
    retrait(s, se, true, id, Some(true)).await
}

async fn montrer_eleve(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<RetraitAnniversaireDto> {
    retrait(s, se, true, id, Some(false)).await
}

async fn retrait_agent(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<RetraitAnniversaireDto> {
    retrait(s, se, false, id, None).await
}

async fn masquer_agent(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<RetraitAnniversaireDto> {
    retrait(s, se, false, id, Some(true)).await
}

async fn montrer_agent(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<RetraitAnniversaireDto> {
    retrait(s, se, false, id, Some(false)).await
}

#[cfg(test)]
mod tests {
    use ent_types::anniversaires::AnniversairesDto;

    /// La fixture que décodent les cœurs Android et iOS suit la forme exacte du DTO servi.
    #[test]
    fn contrat_mobile_anniversaires() {
        let f: serde_json::Value = serde_json::from_str(include_str!(
            "../../../contrat/mobile/anniversaires/anniversaires.json"
        ))
        .unwrap();
        assert_eq!(f["route"], "GET /anniversaires");
        let d: AnniversairesDto = serde_json::from_value(f["corps"].clone()).unwrap();
        assert_eq!(serde_json::to_value(d).unwrap(), f["corps"]);
    }
}
