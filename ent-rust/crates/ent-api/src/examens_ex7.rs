//! Routes du lot EX7 du socle 38 (examens) : sujets confidentiels, journal d'accès, lot d'impression (EXA-170 à 179).
//!
//! L'autorité est `ent-db` (`examens_ex7.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.
//! Les routes rendent la référence du fichier, jamais son contenu (R-EX14).

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex7::{AccesVue, Compromission, LigneLot, NouveauSujet, OuvertureSujet, SujetBanque, SujetPublie, SujetVue};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/examens/epreuves/{id}/sujets", get(liste).post(deposer))
        .route("/examens/epreuves/{id}/sujets/gel", post(geler))
        .route("/examens/epreuves/{id}/sujets/journal", get(journal))
        .route("/examens/epreuves/{id}/sujets/lot-impression", get(lot))
        .route("/examens/epreuves/{id}/sujets/auteurs/{user}", post(auteur_ajouter).delete(auteur_retirer))
        .route("/examens/sujets/{id}/validation", post(valider))
        .route("/examens/sujets/{id}/compromis", post(compromettre))
        .route("/examens/sujets/{id}/ouverture", post(ouvrir))
        .route("/examens/sujets/{id}/impression", post(imprimer))
        .route("/examens/sujets/{id}/publication", post(publier).delete(depublier))
        .route("/examens/sujets/{id}/banque", post(verser).delete(retirer_banque))
        .route("/examens/banque-sujets", get(banque))
        .route("/examens/banque-sujets/{id}/lien", post(lien_banque))
        .route("/examens/mes-sujets-publies", get(mes_sujets_publies))
        .route("/examens/mes-sujets-publies/{id}/lien", post(lien_publie))
        .route(
            "/examens/epreuves/{id}/sujets/fichier",
            post(deposer_fichier).layer(DefaultBodyLimit::max(
                ent_db::upload::PolitiqueFichiers::depuis_env()
                    .limite_corps_base64(ent_db::upload::UsageFichier::Document),
            )),
        )
        .route("/examens/sujets/{id}/lien", post(lien))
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
struct Nombre {
    geles: i64,
}

#[derive(Debug, Deserialize)]
struct Ouverture {
    #[serde(default)]
    telechargement: bool,
}

#[derive(Debug, Deserialize)]
struct Impression {
    salle_epreuve_id: Option<Uuid>,
    exemplaires: i16,
}

async fn liste(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<SujetVue>>> {
    json(st.ent.examens_sujets_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn deposer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(n): Json<NouveauSujet>) -> Res<(StatusCode, Json<Cree>)> {
    st.ent.examens_sujet_deposer_for_actor(s.etablissement_id, s.user_id, &s.role, id, n).await
        .map(|id| (StatusCode::CREATED, Json(Cree { id }))).map_err(map_db)
}

async fn geler(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Nombre>> {
    st.ent.examens_sujets_geler_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map(|geles| Json(Nombre { geles })).map_err(map_db)
}

async fn journal(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<AccesVue>>> {
    json(st.ent.examens_sujets_journal_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn lot(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<LigneLot>>> {
    json(st.ent.examens_impression_lot_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn auteur_ajouter(State(st): State<AppState>, s: EntSession, Path((id, user)): Path<(Uuid, Uuid)>) -> Res<StatusCode> {
    st.ent.examens_sujet_auteur_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, user).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn auteur_retirer(State(st): State<AppState>, s: EntSession, Path((id, user)): Path<(Uuid, Uuid)>) -> Res<StatusCode> {
    st.ent.examens_sujet_auteur_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id, user).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn valider(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.examens_sujet_valider_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn compromettre(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Compromission>> {
    json(st.ent.examens_sujet_compromettre_for_actor(s.etablissement_id, s.user_id, &s.role, id).await)
}

async fn publier(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.examens_sujet_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id, true).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn depublier(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.examens_sujet_publier_for_actor(s.etablissement_id, s.user_id, &s.role, id, false).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn verser(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.examens_sujet_banque_for_actor(s.etablissement_id, s.user_id, &s.role, id, true).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn retirer_banque(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.examens_sujet_banque_for_actor(s.etablissement_id, s.user_id, &s.role, id, false).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn banque(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SujetBanque>>> {
    json(st.ent.examens_banque_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn mes_sujets_publies(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SujetPublie>>> {
    json(st.ent.examens_mes_sujets_publies_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn ouvrir(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Query(q): Query<Ouverture>) -> Res<Json<OuvertureSujet>> {
    json(st.ent.examens_sujet_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, id, q.telechargement).await)
}

async fn imprimer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(i): Json<Impression>) -> Res<StatusCode> {
    st.ent.examens_impression_tracer_for_actor(s.etablissement_id, s.user_id, &s.role, id, i.salle_epreuve_id, i.exemplaires).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct FichierSujet {
    variante: String,
    nom: String,
    contenu_base64: String,
}

#[derive(Debug, Serialize)]
struct Lien {
    url: String,
}

/// EXA-170 : dépôt du fichier lui-même.
async fn deposer_fichier(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(f): Json<FichierSujet>) -> Res<(StatusCode, Json<Cree>)> {
    let octets = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, f.contenu_base64.trim())
        .map_err(|_| (StatusCode::BAD_REQUEST, "Fichier illisible.".to_string()))?;
    st.ent.examens_sujet_deposer_fichier_for_actor(s.etablissement_id, s.user_id, &s.role, id, &f.variante, &f.nom, &octets).await
        .map(|id| (StatusCode::CREATED, Json(Cree { id }))).map_err(map_db)
}

/// Lien court journalisé (gestion et auteurs).
async fn lien(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Lien>> {
    json(st.ent.examens_sujet_lien_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map(|url| Lien { url }))
}

/// Lien court journalisé vers un sujet de la banque.
async fn lien_banque(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Lien>> {
    json(st.ent.examens_banque_lien_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map(|url| Lien { url }))
}

/// Lien court journalisé vers un sujet ou un corrigé publié.
async fn lien_publie(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Lien>> {
    json(st.ent.examens_sujet_publie_lien_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map(|url| Lien { url }))
}
