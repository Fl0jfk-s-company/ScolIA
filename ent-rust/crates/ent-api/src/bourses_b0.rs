//! Routes du lot B0 du socle 26 (bourses) : campagnes, dossiers, instruction, décision, historique.
//!
//! L'autorité est `ent-db` (`bourses_b0.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::bourses_b0::{
    AccorderDossier, CampagneVue, CreerCampagne, DossierVue, HistoriqueDossierVue, InstruireDossier, MotiverDossier, OuvrirDossier,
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
        .route("/bourses/campagnes", get(campagnes).post(creer_campagne))
        .route("/bourses/campagnes/{id}/cloture", post(clore_campagne))
        .route("/bourses/dossiers", get(dossiers).post(ouvrir))
        .route("/bourses/dossiers/{id}/instruction", post(instruire))
        .route("/bourses/dossiers/{id}/accord", post(accorder))
        .route("/bourses/dossiers/{id}/refus", post(refuser))
        .route("/bourses/dossiers/{id}/annulation", post(annuler))
        .route("/bourses/dossiers/{id}/historique", get(historique))
        .route("/eleves/{id}/bourses/dossiers", get(de_l_eleve))
        .route("/moi/bourses", get(mes_dossiers))
        .route("/bourses/dossiers/{id}/pieces", get(pieces).post(joindre_piece))
        .route("/bourses/pieces/{id}/retrait", post(retirer_piece))
        .route("/bourses/dossiers/{id}/echeances", get(echeances).post(generer_echeances))
        .route("/bourses/echeances", get(liste_echeances))
        .route("/bourses/echeances/{id}/versement", post(verser_echeance))
        .route("/moi/bourses/echeances", get(mes_echeances))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

async fn campagnes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CampagneVue>>> {
    json(st.ent.bourses_campagnes_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn creer_campagne(State(st): State<AppState>, s: EntSession, Json(c): Json<CreerCampagne>) -> Res<(StatusCode, Json<CampagneVue>)> {
    st.ent.bourses_campagne_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c).await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn clore_campagne(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<CampagneVue>> {
    json(st.ent.bourses_campagne_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

#[derive(Debug, Deserialize)]
struct FiltreDossiers {
    campagne_id: Uuid,
    statut: Option<String>,
}

async fn dossiers(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltreDossiers>) -> Res<Json<Vec<DossierVue>>> {
    json(st.ent.bourses_dossiers_for_actor(s.etablissement_id, s.user_id, &s.role, f.campagne_id, f.statut).await)
}

async fn ouvrir(State(st): State<AppState>, s: EntSession, Json(c): Json<OuvrirDossier>) -> Res<(StatusCode, Json<DossierVue>)> {
    st.ent.bourses_dossier_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, c).await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn instruire(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<InstruireDossier>) -> Res<Json<DossierVue>> {
    json(st.ent.bourses_dossier_instruire_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn accorder(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<AccorderDossier>) -> Res<Json<DossierVue>> {
    json(st.ent.bourses_dossier_accorder_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn refuser(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<MotiverDossier>) -> Res<Json<DossierVue>> {
    json(st.ent.bourses_dossier_refuser_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn annuler(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<MotiverDossier>) -> Res<Json<DossierVue>> {
    json(st.ent.bourses_dossier_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn historique(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<HistoriqueDossierVue>>> {
    json(st.ent.bourses_dossier_historique_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn de_l_eleve(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<DossierVue>>> {
    json(st.ent.bourses_dossiers_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

/// Lot B1 : la famille et l'élève majeur lisent leurs dossiers (motif codé seulement, jamais le texte libre).
async fn mes_dossiers(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ent_db::bourses_b1::DossierFamilleVue>>> {
    json(st.ent.bourses_mes_dossiers_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

/// Lot B2 : pièces justificatives d'un dossier (liens vers les documents de l'élève).
async fn pieces(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ent_db::bourses_b2::PieceVue>>> {
    json(st.ent.bourses_pieces_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn joindre_piece(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<ent_db::bourses_b2::JoindrePiece>) -> Res<(StatusCode, Json<ent_db::bourses_b2::PieceVue>)> {
    st.ent.bourses_piece_joindre_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retirer_piece(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ent_db::bourses_b2::PieceVue>> {
    json(st.ent.bourses_piece_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

/// Lot B4 : échéances de versement à la famille (trois trimestres, accord en mode `famille`).
async fn echeances(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ent_db::bourses_b4::EcheanceVue>>> {
    json(st.ent.bourses_echeances_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn generer_echeances(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<(StatusCode, Json<Vec<ent_db::bourses_b4::EcheanceVue>>)> {
    st.ent.bourses_echeances_generer_for_actor(s.etablissement_id, s.user_id, &s.role, id).await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn verser_echeance(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<ent_db::bourses_b4::VerserEcheance>) -> Res<Json<ent_db::bourses_b4::EcheanceVue>> {
    json(st.ent.bourses_echeance_verser_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

#[derive(serde::Deserialize)]
struct FiltreEcheances {
    statut: Option<String>,
    trimestre: Option<i16>,
}

async fn liste_echeances(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltreEcheances>) -> Res<Json<Vec<ent_db::bourses_b4::EcheanceVue>>> {
    json(st.ent.bourses_echeances_liste_for_actor(s.etablissement_id, s.user_id, &s.role, f.statut, f.trimestre).await)
}

/// La famille (ou l'élève majeur) lit les versements de ses dossiers : jamais la référence du versement.
async fn mes_echeances(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ent_db::bourses_b4::EcheanceFamilleVue>>> {
    json(st.ent.bourses_mes_echeances_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}
