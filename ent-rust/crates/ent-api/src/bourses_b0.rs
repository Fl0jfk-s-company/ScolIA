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
        .route("/bourses/fonds", get(fonds).post(creer_fonds))
        .route("/bourses/fonds/{id}/plafond", post(plafond_fonds))
        .route("/bourses/fonds/{id}/demandes", get(demandes_fonds))
        .route("/bourses/fonds/{id}/commission", get(commission_fonds))
        .route("/bourses/fonds/demandes", post(deposer_demande_fonds))
        .route("/bourses/fonds/demandes/{id}/commission", post(passer_en_commission))
        .route("/bourses/fonds/demandes/{id}/accord", post(accorder_demande_fonds))
        .route("/bourses/fonds/demandes/{id}/refus", post(refuser_demande_fonds))
        .route("/bourses/fonds/demandes/{id}/annulation", post(annuler_demande_fonds))
        .route("/bourses/fonds/demandes/{id}/historique", get(historique_demande_fonds))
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

/// Lot B5 : fonds social et fonds des cantines (plafond annuel, commission pseudonymisée).
async fn fonds(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ent_db::bourses_b5::FondsVue>>> {
    json(st.ent.bourses_fonds_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn creer_fonds(State(st): State<AppState>, s: EntSession, Json(c): Json<ent_db::bourses_b5::CreerFonds>) -> Res<(StatusCode, Json<ent_db::bourses_b5::FondsVue>)> {
    st.ent.bourses_fonds_creer_for_actor(s.etablissement_id, s.user_id, &s.role, c).await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn plafond_fonds(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<ent_db::bourses_b5::AjusterPlafond>) -> Res<Json<ent_db::bourses_b5::FondsVue>> {
    json(st.ent.bourses_fonds_plafond_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

#[derive(Deserialize)]
struct FiltreFonds {
    statut: Option<String>,
}

async fn demandes_fonds(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Query(f): Query<FiltreFonds>) -> Res<Json<Vec<ent_db::bourses_b5::DemandeVue>>> {
    json(st.ent.bourses_fonds_demandes_for_actor(s.etablissement_id, s.user_id, &s.role, id, f.statut).await)
}

/// Vue de la commission : référence, cible et montants, **jamais l'élève**.
async fn commission_fonds(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Query(f): Query<FiltreFonds>) -> Res<Json<Vec<ent_db::bourses_b5::DemandeCommissionVue>>> {
    json(st.ent.bourses_fonds_commission_for_actor(s.etablissement_id, s.user_id, &s.role, id, f.statut).await)
}

async fn deposer_demande_fonds(State(st): State<AppState>, s: EntSession, Json(c): Json<ent_db::bourses_b5::DeposerDemande>) -> Res<(StatusCode, Json<ent_db::bourses_b5::DemandeVue>)> {
    st.ent.bourses_fonds_demande_deposer_for_actor(s.etablissement_id, s.user_id, &s.role, c).await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn passer_en_commission(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<ent_db::bourses_b5::GesteVersion>) -> Res<Json<ent_db::bourses_b5::DemandeVue>> {
    json(st.ent.bourses_fonds_demande_commission_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn accorder_demande_fonds(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<ent_db::bourses_b5::AccorderDemande>) -> Res<Json<ent_db::bourses_b5::DemandeVue>> {
    json(st.ent.bourses_fonds_demande_accorder_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn refuser_demande_fonds(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<ent_db::bourses_b5::MotiverDemande>) -> Res<Json<ent_db::bourses_b5::DemandeVue>> {
    json(st.ent.bourses_fonds_demande_refuser_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn annuler_demande_fonds(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<ent_db::bourses_b5::MotiverDemande>) -> Res<Json<ent_db::bourses_b5::DemandeVue>> {
    json(st.ent.bourses_fonds_demande_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c).await)
}

async fn historique_demande_fonds(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ent_db::bourses_b5::HistoriqueDemandeVue>>> {
    json(st.ent.bourses_fonds_demande_historique_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}
