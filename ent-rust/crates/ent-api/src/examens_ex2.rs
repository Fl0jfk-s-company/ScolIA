//! Routes du lot EX2 du socle 38 (examens) : sessions, épreuves, publics, candidats (EXA-120 à 130).
//!
//! L'autorité est `ent-db` (`examens_ex2.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex2::{
    CandidatVue, CiblePublic, DuplicationSession, EpreuveVue, ModifEpreuve, Motif, NouvelleEpreuve, NouvelleSession, PublicVue,
    SessionDetail, SessionVue, Version,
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
        .route("/examens/sessions", get(sessions).post(session_creer))
        .route("/examens/sessions/{id}", get(session))
        .route("/examens/sessions/{id}/duplication", post(session_dupliquer))
        .route("/examens/sessions/{id}/planification", post(session_planifier))
        .route("/examens/sessions/{id}/annulation", post(session_annuler))
        .route("/examens/sessions/{id}/epreuves", post(epreuve_ajouter))
        .route("/examens/epreuves/{id}", post(epreuve_modifier))
        .route("/examens/epreuves/{id}/annulation", post(epreuve_annuler))
        .route("/examens/epreuves/{id}/public", get(public).post(public_ajouter))
        .route("/examens/epreuves/{id}/public/{public}/retrait", post(public_retirer))
        .route("/examens/epreuves/{id}/candidats", get(candidats))
        .route("/examens/epreuves/{id}/seances-touchees", get(seances_touchees))
        .route("/examens/epreuves/{id}/neutralisation", post(neutraliser))
        .route("/examens/epreuves/{id}/candidats/recalcul", post(recalculer))
        .route("/examens/candidats/{id}/exemption", post(exempter))
        .route("/examens/sessions/{id}/calendrier-publication", post(calendrier_publier))
        .route("/examens/sessions/{id}/conflits", get(conflits))
        .route("/examens/epreuves/{id}/requisition", get(requisition_apercu).post(requisitionner))
        .route("/examens/mes-epreuves", get(mes_epreuves))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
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
struct NombreCandidats {
    candidats: i64,
}

#[derive(Debug, Serialize)]
struct Recalcul {
    ajoutes: i64,
    retires: i64,
}

#[derive(Debug, Deserialize)]
struct FiltreAnnee {
    annee: Option<Uuid>,
}

async fn sessions(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltreAnnee>) -> Res<Json<Vec<SessionVue>>> {
    json(st.ent.examens_sessions_for_actor(s.etablissement_id, s.user_id, &s.role, f.annee).await)
}

async fn session_creer(State(st): State<AppState>, s: EntSession, Json(n): Json<NouvelleSession>) -> Res<(StatusCode, Json<Cree>)> {
    st.ent.examens_session_creer_for_actor(s.etablissement_id, s.user_id, &s.role, n).await
        .map(|id| (StatusCode::CREATED, Json(Cree { id }))).map_err(map_db)
}

async fn session(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<SessionDetail>> {
    json(st.ent.examens_session_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn session_dupliquer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(d): Json<DuplicationSession>) -> Res<(StatusCode, Json<Cree>)> {
    st.ent.examens_session_dupliquer_for_actor(s.etablissement_id, s.user_id, &s.role, id, d).await
        .map(|id| (StatusCode::CREATED, Json(Cree { id }))).map_err(map_db)
}

async fn session_planifier(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(v): Json<Version>) -> Res<Json<SessionVue>> {
    json(st.ent.examens_session_planifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, v).await)
}

async fn session_annuler(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(m): Json<Motif>) -> Res<StatusCode> {
    st.ent.examens_session_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, m).await
        .map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn epreuve_ajouter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(n): Json<NouvelleEpreuve>) -> Res<(StatusCode, Json<Cree>)> {
    st.ent.examens_epreuve_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, n).await
        .map(|id| (StatusCode::CREATED, Json(Cree { id }))).map_err(map_db)
}

async fn epreuve_modifier(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(m): Json<ModifEpreuve>) -> Res<Json<EpreuveVue>> {
    json(st.ent.examens_epreuve_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, m).await)
}

async fn epreuve_annuler(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(m): Json<Motif>) -> Res<StatusCode> {
    st.ent.examens_epreuve_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, m).await
        .map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn public(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<PublicVue>>> {
    json(st.ent.examens_public_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn public_ajouter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<CiblePublic>) -> Res<Json<NombreCandidats>> {
    json(st.ent.examens_public_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await.map(|candidats| NombreCandidats { candidats }))
}

async fn public_retirer(State(st): State<AppState>, s: EntSession, Path((id, public)): Path<(Uuid, Uuid)>) -> Res<Json<NombreCandidats>> {
    json(st.ent.examens_public_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id, public).await.map(|candidats| NombreCandidats { candidats }))
}

async fn candidats(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<CandidatVue>>> {
    json(st.ent.examens_candidats_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn recalculer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Recalcul>> {
    json(st.ent.examens_candidats_recalculer_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map(|(ajoutes, retires)| Recalcul { ajoutes, retires }))
}

async fn exempter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(m): Json<Motif>) -> Res<StatusCode> {
    st.ent.examens_candidat_exempter_for_actor(s.etablissement_id, s.user_id, &s.role, id, m).await
        .map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

/// EXA-126 : cours touchés par l'épreuve.
async fn seances_touchees(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ent_db::examens_ex2b::SeanceTouchee>>> {
    st.ent
        .examens_seances_touchees_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// EXA-127 : neutraliser les cours entièrement concernés.
async fn neutraliser(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ent_db::examens_ex2b::Neutralisation>> {
    st.ent
        .examens_seances_neutraliser_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// EXA-129 : publier le calendrier ; rend le nombre d'élèves annoncés.
async fn calendrier_publier(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<NombreCandidats>> {
    json(st.ent.examens_calendrier_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map(|candidats| NombreCandidats { candidats: candidats as i64 }))
}

/// EXA-129 : les épreuves à venir des calendriers publiés.
async fn mes_epreuves(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ent_db::examens_ex2c::EpreuveCalendrier>>> {
    json(st.ent.examens_mes_epreuves_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

/// EXA-132 : sorties, stages et exclusions qui croisent une épreuve.
async fn conflits(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ent_db::examens_ex2c::Conflit>>> {
    json(st.ent.examens_conflits_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

/// Ce que ferait la réservation des salles : rien n'est écrit.
async fn requisition_apercu(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ent_db::examens_ex2c::CoursADeplacer>>> {
    json(st.ent.examens_requisition_apercu_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

#[derive(Debug, serde::Deserialize)]
struct Requisitionner {
    #[serde(default = "oui")]
    deplacer: bool,
}

fn oui() -> bool {
    true
}

/// Réserver les salles de l'épreuve et, sauf demande contraire, déplacer les cours qui s'y tenaient.
async fn requisitionner(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(r): Json<Requisitionner>) -> Res<Json<ent_db::examens_ex2c::Requisition>> {
    json(st.ent.examens_salles_requisitionner_for_actor(s.etablissement_id, s.user_id, &s.role, id, r.deplacer).await)
}
