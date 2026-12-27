//! Routes du lot DEM8 du socle 46 : projets des élèves, formation des délégués, absences pour mandat
//! (`/vie-eleves*`) et vue de l'élève (`/mes-projets-eleves`). L'autorité est `ent-db` (`vie_eleves.rs`).
//! Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::vie_eleves::{
    AbsenceMandat, AvisProjet, CreerFormation, DelegueFormation, DeposerProjet, FormationVue,
    MesProjets, PresenceFormation, ProjetVue, ReponseProjet, SuiviProjets,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/mes-projets-eleves", get(mes_projets).post(deposer))
        .route("/vie-eleves/projets", get(projets))
        .route("/vie-eleves/projets/{id}/avis", post(avis))
        .route("/vie-eleves/projets/{id}/transmission", post(transmettre))
        .route("/vie-eleves/projets/{id}/reponse", post(repondre))
        .route("/vie-eleves/projets/{id}/suite", post(suivre))
        .route(
            "/vie-eleves/formations",
            get(formations).post(creer_formation),
        )
        .route("/vie-eleves/formations/{id}/presences", post(presences))
        .route("/vie-eleves/delegues", get(delegues))
        .route("/vie-eleves/absences", get(absences))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

async fn mes_projets(State(st): State<AppState>, s: EntSession) -> Res<Json<MesProjets>> {
    json(
        st.ent
            .mes_projets_eleves_for_actor(s.etablissement_id, s.user_id)
            .await,
    )
}

async fn deposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<DeposerProjet>,
) -> Res<(StatusCode, Json<ProjetVue>)> {
    st.ent
        .projet_eleves_deposer_for_actor(s.etablissement_id, s.user_id, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn projets(State(st): State<AppState>, s: EntSession) -> Res<Json<SuiviProjets>> {
    json(
        st.ent
            .projets_eleves_for_actor(s.etablissement_id, s.user_id, s.role.as_str())
            .await,
    )
}

async fn avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<AvisProjet>,
) -> Res<Json<ProjetVue>> {
    json(
        st.ent
            .projet_eleves_avis_for_actor(s.etablissement_id, s.user_id, s.role.as_str(), id, c)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Transmission {
    seance_id: Uuid,
}

async fn transmettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Transmission>,
) -> Res<Json<ProjetVue>> {
    json(
        st.ent
            .projet_eleves_transmettre_for_actor(
                s.etablissement_id,
                s.user_id,
                s.role.as_str(),
                id,
                c.seance_id,
            )
            .await,
    )
}

async fn repondre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ReponseProjet>,
) -> Res<Json<ProjetVue>> {
    json(
        st.ent
            .projet_eleves_repondre_for_actor(s.etablissement_id, s.user_id, s.role.as_str(), id, c)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Suite {
    etat: String,
}

async fn suivre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Suite>,
) -> Res<Json<ProjetVue>> {
    json(
        st.ent
            .projet_eleves_suivre_for_actor(
                s.etablissement_id,
                s.user_id,
                s.role.as_str(),
                id,
                &c.etat,
            )
            .await,
    )
}

async fn formations(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<FormationVue>>> {
    json(
        st.ent
            .formations_delegues_for_actor(s.etablissement_id, s.user_id, s.role.as_str())
            .await,
    )
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

async fn creer_formation(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<CreerFormation>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .formation_delegues_creer_for_actor(s.etablissement_id, s.user_id, s.role.as_str(), c)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Presences {
    presences: Vec<PresenceFormation>,
}

async fn presences(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Presences>,
) -> Res<StatusCode> {
    st.ent
        .formation_delegues_presences_for_actor(
            s.etablissement_id,
            s.user_id,
            s.role.as_str(),
            id,
            c.presences,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn delegues(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DelegueFormation>>> {
    json(
        st.ent
            .delegues_formation_for_actor(s.etablissement_id, s.user_id, s.role.as_str())
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn absences(
    State(st): State<AppState>,
    s: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<AbsenceMandat>>> {
    json(
        st.ent
            .absences_mandat_for_actor(s.etablissement_id, s.user_id, s.role.as_str(), p.du, p.au)
            .await,
    )
}
