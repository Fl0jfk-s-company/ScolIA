//! Organismes tiers et contacts (socle 4, lot A6). Droits et cloisonnement : `ent_db::organismes`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::organismes::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/organismes", get(lister).post(creer))
        .route("/organismes/{id}", put(modifier))
        .route("/organismes/{id}/contacts", post(ajouter_contact))
        .route("/organismes/contacts/{id}/clore", post(clore_contact))
        .route("/organismes/{id}/compte", post(rattacher_compte))
}

async fn lister(State(st): State<AppState>, s: EntSession) -> Res<Json<OrganismesDto>> {
    s.require_staff()?;
    let l = st
        .ent
        .organismes_payeurs_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(l))
}

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<OrganismeSaisieBody>,
) -> Res<StatusCode> {
    s.require_staff()?;
    st.ent
        .creer_organisme_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OrganismeSaisieBody>,
) -> Res<StatusCode> {
    s.require_staff()?;
    st.ent
        .modifier_organisme_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ajouter_contact(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjouterContactOrganismeBody>,
) -> Res<StatusCode> {
    s.require_staff()?;
    st.ent
        .ajouter_contact_organisme_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn clore_contact(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.require_staff()?;
    st.ent
        .clore_contact_organisme_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn rattacher_compte(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RattacherCompteBody>,
) -> Res<StatusCode> {
    s.require_staff()?;
    st.ent
        .rattacher_compte_organisme_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.compte_id,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
