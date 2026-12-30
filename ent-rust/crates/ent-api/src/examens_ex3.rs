//! Routes du lot EX3 du socle 38 (examens) : salles d'épreuve, placement, voisins séparés, contrôle (EXA-140 à 148).
//!
//! L'autorité est `ent-db` (`examens_ex3.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex3::{
    Controle, DeplacerPlace, ModifSalle, NouvelleSalle, PaireVoisins, PlaceVue, PlanVue, SalleVue,
    VoisinsVue,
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
            "/examens/epreuves/{id}/salles",
            get(salles).post(salle_ajouter),
        )
        .route("/examens/salles/{id}", post(salle_modifier))
        .route("/examens/salles/{id}/retrait", post(salle_retirer))
        .route(
            "/examens/epreuves/{id}/placement/proposition",
            get(proposer),
        )
        .route(
            "/examens/epreuves/{id}/placement/application",
            post(appliquer),
        )
        .route(
            "/examens/epreuves/{id}/convocations/envoi",
            post(envoyer_convocations),
        )
        .route("/examens/epreuves/{id}/places", get(places))
        .route("/examens/epreuves/{id}/controle", get(controle))
        .route("/examens/candidats/{id}/place", post(deplacer))
        .route("/examens/candidats/{id}/place/liberation", post(liberer))
        .route(
            "/examens/sessions/{id}/voisins",
            get(voisins).post(voisin_ajouter),
        )
        .route(
            "/examens/sessions/{id}/voisins/retrait",
            post(voisin_retirer),
        )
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

async fn salles(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SalleVue>>> {
    json(
        st.ent
            .examens_salles_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn salle_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(n): Json<NouvelleSalle>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_salle_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn salle_modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<ModifSalle>,
) -> Res<StatusCode> {
    st.ent
        .examens_salle_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, m)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn salle_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_salle_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn proposer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PlanVue>> {
    json(
        st.ent
            .examens_placement_proposer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn appliquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PlanVue>> {
    json(
        st.ent
            .examens_placement_appliquer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn envoyer_convocations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<usize>> {
    json(
        st.ent
            .examens_convocations_envoyer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn places(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PlaceVue>>> {
    json(
        st.ent
            .examens_places_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn controle(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Controle>> {
    json(
        st.ent
            .examens_controle_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn deplacer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DeplacerPlace>,
) -> Res<StatusCode> {
    st.ent
        .examens_place_deplacer_for_actor(s.etablissement_id, s.user_id, &s.role, id, d)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn liberer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .examens_place_liberer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn voisins(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<VoisinsVue>>> {
    json(
        st.ent
            .examens_voisins_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn voisin_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PaireVoisins>,
) -> Res<StatusCode> {
    st.ent
        .examens_voisin_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, p)
        .await
        .map(|()| StatusCode::CREATED)
        .map_err(map_db)
}

async fn voisin_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PaireVoisins>,
) -> Res<StatusCode> {
    st.ent
        .examens_voisin_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id, p)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
