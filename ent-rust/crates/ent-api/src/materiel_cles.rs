//! Routes `/materiel/cles*` et `/materiel/casiers*` du socle 44, lot RM5. Aucune règle ici : voir `ent-db/materiel_cles.rs`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::materiel_cles::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/materiel/cles", get(tableau).post(cle_creer))
        .route("/materiel/cles/moi", get(miennes))
        .route("/materiel/cles/reglage", post(reglage))
        .route("/materiel/cles/serrures", post(serrure))
        .route("/materiel/cles/trousseaux", post(trousseau))
        .route("/materiel/cles/remises", post(remettre))
        .route("/materiel/cles/remises/{id}/recue", post(recue))
        .route("/materiel/cles/pertes", post(perte))
        .route("/materiel/cles/pertes/{id}/decision", post(decision))
        .route("/materiel/casiers", get(casiers).post(casiers_creer))
        .route("/materiel/casiers/personnes", get(personnes))
        .route("/materiel/casiers/{id}/etat", post(casier_etat))
        .route("/materiel/casiers/{id}/attribuer", post(attribuer))
        .route("/materiel/casiers/attributions/{id}/liberer", post(liberer))
        .route(
            "/materiel/casiers/classes/{id}/attribuer",
            post(attribuer_classe),
        )
}

macro_rules! ok {
    ($e:expr) => {
        Ok(Json($e.await.map_err(map_db)?))
    };
}

async fn tableau(State(s): State<AppState>, session: EntSession) -> Res<Json<TableauClesDto>> {
    ok!(s.ent.cles_tableau(&acteur(&session)))
}

async fn miennes(State(s): State<AppState>, session: EntSession) -> Res<Json<MesClesDto>> {
    ok!(s.ent.cles_miennes(&acteur(&session)))
}

async fn reglage(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ReglageClesDto>,
) -> Res<Json<ReglageClesDto>> {
    ok!(s.ent.cles_reglage(&acteur(&session), b))
}

async fn serrure(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SerrureSaisieDto>,
) -> Res<Json<Uuid>> {
    ok!(s.ent.cles_serrure_creer(&acteur(&session), b))
}

async fn cle_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CleSaisieDto>,
) -> Res<Json<Uuid>> {
    ok!(s.ent.cles_creer(&acteur(&session), b))
}

async fn trousseau(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<TrousseauSaisieDto>,
) -> Res<Json<Uuid>> {
    ok!(s.ent.cles_trousseau(&acteur(&session), b))
}

async fn remettre(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RemiseSaisieDto>,
) -> Res<Json<Vec<Uuid>>> {
    ok!(s.ent.cles_remettre(&acteur(&session), b))
}

async fn recue(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<()>> {
    ok!(s.ent.cles_accuser(&acteur(&session), id))
}

async fn perte(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<PerteSaisieDto>,
) -> Res<Json<Uuid>> {
    ok!(s.ent.cles_perte_declarer(&acteur(&session), b))
}

#[derive(Debug, Deserialize)]
struct Decision {
    decision: String,
}

async fn decision(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Decision>,
) -> Res<Json<()>> {
    ok!(s.ent.cles_perte_decider(&acteur(&session), id, &b.decision))
}

async fn casiers(State(s): State<AppState>, session: EntSession) -> Res<Json<TableauCasiersDto>> {
    ok!(s.ent.casiers_tableau(&acteur(&session)))
}

async fn casiers_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CasiersSaisieDto>,
) -> Res<Json<LotCasiersDto>> {
    ok!(s.ent.casiers_creer(&acteur(&session), b))
}

#[derive(Debug, Deserialize)]
struct Recherche {
    public: String,
    q: String,
}

async fn personnes(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<Recherche>,
) -> Res<Json<Vec<(Uuid, String)>>> {
    ok!(s.ent.casiers_personnes(&acteur(&session), &f.public, &f.q))
}

async fn casier_etat(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CasierEtatDto>,
) -> Res<Json<()>> {
    ok!(s.ent.casiers_etat(&acteur(&session), id, b))
}

async fn attribuer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AttributionSaisieDto>,
) -> Res<Json<Uuid>> {
    ok!(s.ent.casiers_attribuer(&acteur(&session), id, b))
}

async fn liberer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LiberationSaisieDto>,
) -> Res<Json<()>> {
    ok!(s.ent.casiers_liberer(&acteur(&session), id, b))
}

async fn attribuer_classe(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotCasiersDto>> {
    ok!(s.ent.casiers_attribuer_classe(&acteur(&session), id))
}
