//! Routes HTTP de recrutement, DPAE, titres de séjour, registre unique (RH2c) (socle 49, paie).
//!
//! L'autorité est `ent-db` : **aucun contrôle de rôle codé en dur ici**. Aucune réponse n'est mise en cache.

#![allow(clippy::too_many_arguments)]

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::paie_rh::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/postes", post(h_rh_ouvrir_poste_a).get(h_rh_postes_a))
        .route("/rh/postes/{id}/fermeture", post(h_rh_fermer_poste_a))
        .route("/rh/postes/{id}/candidats", post(h_rh_enregistrer_candidat_a).get(h_rh_candidats_a))
        .route("/rh/candidats/{id}/decision", post(h_rh_decider_candidat_a))
        .route("/rh/candidats/purge", post(h_rh_purger_candidats_a))
        .route("/rh/contrats/{id}/dpae", post(h_rh_attester_dpae_a))
        .route("/rh/dpae/manquantes", get(h_rh_dpae_manquantes_a))
        .route("/rh/salaries/{id}/titre-sejour", post(h_rh_saisir_titre_sejour_a))
        .route("/rh/titres-sejour/echeances", get(h_rh_titres_sejour_a_echeance_a))
        .route("/rh/requalification/alertes", get(h_rh_alertes_requalification_a))
        .route("/rh/registre-unique", get(h_rh_registre_unique_a))
        .route("/rh/salaries/{id}/lien-embauche", post(h_rh_creer_lien_embauche_a))
        .route("/rh/salaries/{id}/embauche-reponses", get(h_rh_embauche_reponses_a))
        // Routes publiques : le jeton du lien, dans le corps (jamais dans l'adresse), fait foi ; débit limité.
        .route("/public/rh/embauche/consulter", post(h_embauche_consulter))
        .route("/public/rh/embauche/repondre", post(h_embauche_repondre))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

/// `POST /rh/postes`
async fn h_rh_ouvrir_poste_a(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<OuvrirPosteBody>,
) -> Res<(StatusCode, Json<PosteDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_ouvrir_poste_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `GET /rh/postes`
async fn h_rh_postes_a(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<PosteDto>>> {
    st.ent
        .rh_postes_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhFermerPosteA {
    le: Option<NaiveDate>,
}

/// `POST /rh/postes/{id}/fermeture`
async fn h_rh_fermer_poste_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<QRhFermerPosteA>,
) -> Res<StatusCode> {
    let maintenant = Utc::now();
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_fermer_poste_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            q.le.unwrap_or(aujourdhui),
            maintenant,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// `POST /rh/postes/{id}/candidats`
async fn h_rh_enregistrer_candidat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EnregistrerCandidatBody>,
) -> Res<(StatusCode, Json<CandidatDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_enregistrer_candidat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `GET /rh/postes/{id}/candidats`
async fn h_rh_candidats_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<CandidatDto>>> {
    st.ent
        .rh_candidats_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/candidats/{id}/decision`
async fn h_rh_decider_candidat_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderCandidatBody>,
) -> Res<StatusCode> {
    let maintenant = Utc::now();
    st.ent
        .rh_decider_candidat_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhPurgerCandidatsA {
    au: Option<NaiveDate>,
}

/// `POST /rh/candidats/purge`
async fn h_rh_purger_candidats_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhPurgerCandidatsA>,
) -> Res<Json<i64>> {
    let maintenant = Utc::now();
    let aujourdhui = domain_eleve::horloge::jour_paris();
    // Une date future effacerait des dossiers dont le délai de conservation n'est pas écoulé.
    let au = q.au.unwrap_or(aujourdhui);
    if au > aujourdhui {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "la date de purge ne peut pas être dans le futur".to_string()));
    }
    st.ent
        .rh_purger_candidats_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            au,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/contrats/{id}/dpae`
async fn h_rh_attester_dpae_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AttesterDpaeBody>,
) -> Res<(StatusCode, Json<DpaeDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_attester_dpae_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhDpaeManquantesA {
    au: Option<NaiveDate>,
}

/// `GET /rh/dpae/manquantes`
async fn h_rh_dpae_manquantes_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhDpaeManquantesA>,
) -> Res<Json<Vec<DpaeManquanteDto>>> {
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_dpae_manquantes_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/titre-sejour`
async fn h_rh_saisir_titre_sejour_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SaisirTitreSejourBody>,
) -> Res<StatusCode> {
    let maintenant = Utc::now();
    st.ent
        .rh_saisir_titre_sejour_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhTitresSejourAEcheanceA {
    au: Option<NaiveDate>,
}

/// `GET /rh/titres-sejour/echeances`
async fn h_rh_titres_sejour_a_echeance_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhTitresSejourAEcheanceA>,
) -> Res<Json<Vec<TitreSejourDto>>> {
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_titres_sejour_a_echeance_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhAlertesRequalificationA {
    au: Option<NaiveDate>,
}

/// `GET /rh/requalification/alertes`
async fn h_rh_alertes_requalification_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhAlertesRequalificationA>,
) -> Res<Json<Vec<AlerteRequalificationDto>>> {
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_alertes_requalification_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhRegistreUniqueA {
    au: Option<NaiveDate>,
}

/// `GET /rh/registre-unique`
async fn h_rh_registre_unique_a(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<QRhRegistreUniqueA>,
) -> Res<Json<Vec<RegistreLigneDto>>> {
    let maintenant = Utc::now();
    let aujourdhui = domain_eleve::horloge::jour_paris();
    st.ent
        .rh_registre_unique_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.au.unwrap_or(aujourdhui),
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct QRhCreerLienEmbaucheA {
    jours: Option<i64>,
}

/// `POST /rh/salaries/{id}/lien-embauche`
async fn h_rh_creer_lien_embauche_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<QRhCreerLienEmbaucheA>,
) -> Res<(StatusCode, Json<LienEmbaucheDto>)> {
    let maintenant = Utc::now();
    st.ent
        .rh_creer_lien_embauche_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            q.jours.unwrap_or(7),
            maintenant,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// `POST /public/rh/embauche/consulter` : sans session ; ne consomme pas le lien.
async fn h_embauche_consulter(
    State(st): State<AppState>,
    Json(b): Json<JetonEmbaucheBody>,
) -> Res<Json<EmbaucheAccueilDto>> {
    st.ent
        .rh_embauche_consulter(&b.jeton, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /public/rh/embauche/repondre` : sans session ; consomme le lien (usage unique).
async fn h_embauche_repondre(
    State(st): State<AppState>,
    Json(b): Json<EmbaucheReponseBody>,
) -> Res<StatusCode> {
    st.ent
        .rh_embauche_repondre(&b, Utc::now())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// `GET /rh/salaries/{id}/embauche-reponses`
async fn h_rh_embauche_reponses_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EmbaucheReponseDto>>> {
    st.ent
        .rh_embauche_reponses_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
