//! Routes du lot EX11 du socle 38 (examens) : CCF, chef-d'œuvre, procès-verbaux (EXA-300 à 308).
//!
//! L'autorité est `ent-db` (`examens_ex11.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.
//! La transmission à l'application nationale n'est qu'une déclaration (R-EX22).

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex11::{
    ChefOeuvre, EvaluationCcf, HabilitationVue, NouvelleHabilitation, NouvelleSituation,
    SituationVue,
};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/examens/ccf/habilitations",
            get(habilitations).post(habilitation_ajouter),
        )
        .route(
            "/examens/epreuves/{id}/ccf/situations",
            get(tableau).post(situation_creer),
        )
        .route(
            "/examens/ccf/situations/{id}/candidats/{candidat}/evaluation",
            post(evaluer),
        )
        .route("/examens/ccf/situations/{id}/pv", post(pv_arreter))
        .route("/examens/ccf/situations/{id}/pv/signature", post(pv_signer))
        .route(
            "/examens/ccf/situations/{id}/transmission",
            post(transmission),
        )
        .route("/examens/ccf/eleves/{id}/chef-oeuvre", get(chef_oeuvre))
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

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Serialize)]
struct Note {
    note: Option<f64>,
}

#[derive(Debug, Serialize)]
struct Empreinte {
    empreinte: String,
}

async fn habilitations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<HabilitationVue>>> {
    json(
        st.ent
            .examens_ccf_habilitations_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn habilitation_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleHabilitation>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_ccf_habilitation_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn tableau(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SituationVue>>> {
    json(
        st.ent
            .examens_ccf_tableau_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn situation_creer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleSituation>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_ccf_situation_creer_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn evaluer(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, candidat)): Path<(Uuid, Uuid)>,
    Json(e): Json<EvaluationCcf>,
) -> Res<Json<Note>> {
    st.ent
        .examens_ccf_evaluer_for_actor(s.etablissement_id, s.user_id, &s.role, id, candidat, e)
        .await
        .map(|note| Json(Note { note }))
        .map_err(map_db)
}

async fn pv_arreter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Empreinte>> {
    st.ent
        .examens_ccf_pv_arreter_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|empreinte| Json(Empreinte { empreinte }))
        .map_err(map_db)
}

async fn pv_signer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_ccf_pv_signer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn transmission(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_ccf_transmission_declarer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn chef_oeuvre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ChefOeuvre>> {
    json(
        st.ent
            .examens_ccf_chef_oeuvre_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
