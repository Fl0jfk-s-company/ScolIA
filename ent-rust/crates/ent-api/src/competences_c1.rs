//! Routes du lot C1 du socle 22 (compétences) : référentiel national, référentiels de l'établissement, paramètres de l'année.
//!
//! L'autorité est `ent-db` (`competences_c1.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en
//! cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::competences_c1::{
    AjouterElement, CreerReferentiel, ElementVue, ModifierElement, ParametreVue, ReferentielNational, ReferentielVue, ReglerParametre,
    VersionDetail,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use ent_db::competences_c1b::{CorrespondanceVue, PoserCorrespondance};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/competences/national", get(national))
        .route("/competences/referentiels", get(referentiels).post(creer))
        .route("/competences/referentiels/{id}", get(referentiel))
        .route("/competences/referentiels/{id}/brouillon", post(ouvrir_brouillon))
        .route("/competences/versions/{id}", get(version))
        .route("/competences/versions/{id}/elements", post(ajouter_element))
        .route("/competences/versions/{id}/publication", post(publier))
        .route("/competences/versions/{id}/correspondance", get(correspondance).post(poser_correspondance))
        .route("/competences/elements/{id}", put(modifier_element).delete(supprimer_element))
        .route("/competences/elements/{id}/retrait", post(retirer_element))
        .route("/competences/parametres", get(parametres).put(regler))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

async fn national(State(st): State<AppState>, s: EntSession) -> Res<Json<ReferentielNational>> {
    json(st.ent.competences_national_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn referentiels(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ReferentielVue>>> {
    json(st.ent.competences_referentiels_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn creer(State(st): State<AppState>, s: EntSession, Json(c): Json<CreerReferentiel>) -> Res<(StatusCode, Json<ReferentielVue>)> {
    st.ent.competences_referentiel_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c).await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn referentiel(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ReferentielVue>> {
    json(st.ent.competences_referentiel_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn ouvrir_brouillon(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<(StatusCode, Json<VersionDetail>)> {
    st.ent.competences_brouillon_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, id).await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn version(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<VersionDetail>> {
    json(st.ent.competences_version_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn ajouter_element(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<AjouterElement>) -> Res<(StatusCode, Json<ElementVue>)> {
    st.ent.competences_element_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn correspondance(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<CorrespondanceVue>> {
    st.ent.competences_correspondance_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map(Json).map_err(map_db)
}

async fn poser_correspondance(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<PoserCorrespondance>) -> Res<Json<u32>> {
    st.ent.competences_correspondance_poser_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await.map(Json).map_err(map_db)
}

async fn publier(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<VersionDetail>> {
    json(st.ent.competences_version_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn modifier_element(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<ModifierElement>) -> Res<Json<ElementVue>> {
    json(st.ent.competences_element_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn supprimer_element(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.competences_element_supprimer_for_actor(s.etablissement_id, s.user_id, &s.role, id).await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer_element(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ElementVue>> {
    json(st.ent.competences_element_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

#[derive(Debug, Deserialize)]
struct FiltreAnnee {
    annee: Uuid,
}

async fn parametres(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltreAnnee>) -> Res<Json<Vec<ParametreVue>>> {
    json(st.ent.competences_parametres_for_actor(s.etablissement_id, s.user_id, &s.role, f.annee).await)
}

async fn regler(State(st): State<AppState>, s: EntSession, Json(c): Json<ReglerParametre>) -> Res<Json<ParametreVue>> {
    json(st.ent.competences_parametre_regler_for_actor(s.etablissement_id, s.user_id, &s.role, c).await)
}
