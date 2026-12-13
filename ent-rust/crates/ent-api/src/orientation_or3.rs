//! Routes du lot OR3 du socle 37 (orientation) : entretiens d'orientation, rencontres obligatoires, faits partagés par la
//! psychologue, fil de parcours d'un élève.
//!
//! L'autorité est `ent-db` (`orientation_or3.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::orientation_or3::{
    AnnulerEntretien, DemanderEntretien, EntretienVue, FaitPsyVue, FilEntree, FiltreRencontres,
    FixerEntretien, MarquerRencontre, OuvrirRencontres, PartagerFaitPsy, RencontreVue,
    TableauRencontres, TenirEntretien, VersionEntretien,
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
        .route("/orientation/entretiens", post(entretien_demander))
        .route("/orientation/entretiens/{id}", get(entretien))
        .route("/orientation/entretiens/{id}/rendez-vous", put(entretien_fixer).post(entretien_fixer))
        .route("/orientation/entretiens/{id}/tenue", post(entretien_tenir))
        .route("/orientation/entretiens/{id}/suites", post(entretien_publier_suites))
        .route("/orientation/entretiens/{id}/annulation", post(entretien_annuler))
        .route("/orientation/eleves/{eleve}/entretiens", get(entretiens_eleve))
        .route("/orientation/eleves/{eleve}/fil", get(fil))
        .route(
            "/orientation/eleves/{eleve}/faits-psy",
            get(faits_psy).post(fait_psy_partager),
        )
        .route("/orientation/faits-psy/{id}/retrait", post(fait_psy_retirer))
        .route("/orientation/rencontres", get(rencontres))
        .route("/orientation/rencontres/ouverture", post(rencontres_ouvrir))
        .route("/orientation/rencontres/eleves/{eleve}", put(rencontre_marquer).post(rencontre_marquer))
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
struct Ouverture {
    crees: i64,
}

async fn entretien_demander(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<DemanderEntretien>,
) -> Res<(StatusCode, Json<EntretienVue>)> {
    st.ent
        .orientation_entretien_demander_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn entretien(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<EntretienVue>> {
    json(st.ent.orientation_entretien_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn entretien_fixer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<FixerEntretien>,
) -> Res<Json<EntretienVue>> {
    json(st.ent.orientation_entretien_fixer_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn entretien_tenir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<TenirEntretien>,
) -> Res<Json<EntretienVue>> {
    json(st.ent.orientation_entretien_tenir_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn entretien_publier_suites(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<VersionEntretien>,
) -> Res<Json<EntretienVue>> {
    json(st.ent.orientation_entretien_publier_suites_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn entretien_annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<AnnulerEntretien>,
) -> Res<Json<EntretienVue>> {
    json(st.ent.orientation_entretien_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn entretiens_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<EntretienVue>>> {
    json(st.ent.orientation_entretiens_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, eleve).await)
}

async fn fil(State(st): State<AppState>, s: EntSession, Path(eleve): Path<Uuid>) -> Res<Json<Vec<FilEntree>>> {
    json(st.ent.orientation_fil_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, eleve).await)
}

async fn faits_psy(State(st): State<AppState>, s: EntSession, Path(eleve): Path<Uuid>) -> Res<Json<Vec<FaitPsyVue>>> {
    json(st.ent.orientation_faits_psy_for_actor(s.etablissement_id, s.user_id, &s.role, eleve).await)
}

async fn fait_psy_partager(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
    Json(c): Json<PartagerFaitPsy>,
) -> Res<(StatusCode, Json<FaitPsyVue>)> {
    st.ent
        .orientation_fait_psy_partager_for_actor(s.etablissement_id, s.user_id, &s.role, eleve, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn fait_psy_retirer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent
        .orientation_fait_psy_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn rencontres(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreRencontres>,
) -> Res<Json<TableauRencontres>> {
    json(st.ent.orientation_rencontres_for_actor(s.etablissement_id, s.user_id, &s.role, f).await)
}

async fn rencontres_ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<OuvrirRencontres>,
) -> Res<Json<Ouverture>> {
    json(
        st.ent
            .orientation_rencontres_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, c)
            .await
            .map(|crees| Ouverture { crees }),
    )
}

async fn rencontre_marquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
    Json(c): Json<MarquerRencontre>,
) -> Res<Json<RencontreVue>> {
    json(st.ent.orientation_rencontre_marquer_for_actor(s.etablissement_id, s.user_id, &s.role, eleve, c).await)
}
