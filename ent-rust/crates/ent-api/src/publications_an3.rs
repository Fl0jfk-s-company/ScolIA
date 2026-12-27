//! Socle 17, lot AN3 : suivi de lecture, prise de connaissance, relance des non-lecteurs.
//! Les droits, la portée et le cloisonnement des familles sont jugés par `ent-db` ; ces routes ne font que
//! traduire HTTP ↔ service.

use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::publications::{ConfirmationPublication, PublicationVue};
use ent_db::publications_an3::{
    ApercuRelance, FamilleNonTouchee, PriseConnaissance, ReglagesSuivi, RelanceFaite,
    SuiviPublication,
};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (axum::http::StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/publications/familles-non-touchees",
            get(familles_non_touchees),
        )
        .route("/publications/{id}/suivi-reglages", put(regler_suivi))
        .route(
            "/publications/{id}/prise-de-connaissance",
            post(prendre_connaissance),
        )
        .route("/publications/{id}/suivi", get(suivi))
        .route("/publications/{id}/preuve.csv", get(preuve))
        .route("/publications/{id}/relance/apercu", post(relance_apercu))
        .route("/publications/{id}/relance", post(relancer))
}

async fn regler_suivi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReglagesSuivi>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_regler_suivi_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn prendre_connaissance(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PriseConnaissance>> {
    s.ent
        .pub_prendre_connaissance_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn suivi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SuiviPublication>> {
    s.ent
        .pub_suivi_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relance_apercu(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ApercuRelance>> {
    s.ent
        .pub_relance_apercu_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmationPublication>,
) -> Res<Json<RelanceFaite>> {
    s.ent
        .pub_relancer_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn familles_non_touchees(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<FamilleNonTouchee>>> {
    s.ent
        .pub_familles_non_touchees_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// Preuve de diffusion aux personnels : un tableur, jamais mis en cache ni interprété.
async fn preuve(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    use axum::http::{header, HeaderValue};
    let csv = s
        .ent
        .pub_preuve_csv_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    let mut r = axum::response::Response::new(axum::body::Body::from(csv));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"preuve-diffusion.csv\""),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    Ok(r)
}
