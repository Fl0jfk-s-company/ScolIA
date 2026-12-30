//! Invitations à un événement de l'agenda (socle 17, AN4). Droits et règles : `ent-db`.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::evenements_invitations::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/invitations/miennes", get(miennes))
        .route("/invitations/{id}/reponse", post(repondre))
        .route("/evenements-invitations", get(evenements))
        .route(
            "/evenements/{id}/invitation",
            get(tableau).post(regler).put(regler),
        )
        .route("/evenements/{id}/invitation/ouvrir", post(ouvrir))
        .route("/evenements/{id}/invitation/clore", post(clore))
        .route("/evenements/{id}/invitation/relancer", post(relancer))
        .route("/evenements/{id}/invitation/export.csv", get(export))
        .route("/evenements/{id}/invites/import", post(importer))
        .route("/evenements/{id}/invites/{iid}", put(saisir))
        .route("/evenements/{id}/invites/{iid}/presence", post(pointer))
}

async fn miennes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<MonInvitationDto>>> {
    s.ent
        .evt_inv_miennes(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn repondre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponseInvitationBody>,
) -> Res<Json<MonInvitationDto>> {
    s.ent
        .evt_inv_repondre(se.etablissement_id, se.user_id, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn evenements(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<EvenementInvitableDto>>> {
    s.ent
        .evt_inv_evenements(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn tableau(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<TableauInvitationDto>> {
    s.ent
        .evt_inv_tableau(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReglageInvitationBody>,
) -> Res<StatusCode> {
    s.ent
        .evt_inv_regler(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn ouvrir(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<i64>> {
    s.ent
        .evt_inv_ouvrir(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn clore(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .evt_inv_clore(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn relancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<i64>> {
    s.ent
        .evt_inv_relancer(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn importer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ImportInvitesBody>,
) -> Res<Json<ImportInvitesDto>> {
    s.ent
        .evt_inv_importer(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn saisir(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, iid)): Path<(Uuid, Uuid)>,
    Json(b): Json<ReponseInvitationBody>,
) -> Res<StatusCode> {
    s.ent
        .evt_inv_saisir(se.etablissement_id, se.user_id, &se.role, id, iid, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn pointer(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, iid)): Path<(Uuid, Uuid)>,
    Json(b): Json<PresenceInviteBody>,
) -> Res<StatusCode> {
    s.ent
        .evt_inv_pointer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            iid,
            b.presents,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn export(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let csv = s
        .ent
        .evt_inv_csv(se.etablissement_id, se.user_id, &se.role, id)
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
        HeaderValue::from_static("attachment; filename=\"invites.csv\""),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    Ok(r)
}
