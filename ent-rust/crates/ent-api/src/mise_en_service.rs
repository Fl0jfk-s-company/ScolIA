//! Socle 28 : mise en service (`/mise-en-service…`), modules, activation des comptes, contrat avec la plateforme.
//!
//! L'autorité est `ent-db` (`portes.rs`, `activation.rs`, `contrat.rs`). Les gestes de l'opérateur de la plateforme n'ont aucune route :
//! ils passent par `ent-api plateforme-contrat`.

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::mise_en_service::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{base_url_publique, map_db};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/mise-en-service", get(vue))
        .route("/mise-en-service/reglage", put(regler))
        .route("/mise-en-service/portes/{porte}", put(porte))
        .route("/mise-en-service/portes/{porte}/date", put(porte_date))
        .route("/mise-en-service/prerequis/{code}", put(prerequis_declarer))
        .route("/mise-en-service/etapes/{code}", put(etape))
        .route("/mise-en-service/essai-avis", post(essai_avis))
        .route("/mise-en-service/essai-avis/{id}", put(essai_avis_reponse))
        .route("/mise-en-service/journal", get(journal))
        .route("/mise-en-service/dossier/pdf", get(dossier_pdf))
        .route("/mise-en-service/modules", get(modules))
        .route("/mise-en-service/modules/{code}", put(module_regler))
        .route("/mise-en-service/activation", get(activation))
        .route("/mise-en-service/guichet", get(guichet))
        .route("/mise-en-service/guichet/{compte}", post(guichet_activer))
        .route("/mise-en-service/contrat", get(contrat))
        .route(
            "/mise-en-service/contrat/factures/{id}/pdf",
            get(facture_pdf),
        )
}

async fn vue(State(s): State<AppState>, se: EntSession) -> Res<Json<MiseEnServiceVue>> {
    s.ent
        .mise_en_service(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglageMiseEnService>,
) -> Res<StatusCode> {
    s.ent
        .mise_en_service_regler(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn porte(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<ChangerPorte>,
) -> Res<StatusCode> {
    s.ent
        .porte_changer(se.etablissement_id, se.user_id, &se.role, &code, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn porte_date(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<PlanifierPorte>,
) -> Res<StatusCode> {
    s.ent
        .porte_planifier(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &code,
            b.prevue_le,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn prerequis_declarer(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<AttesterPrerequis>,
) -> Res<StatusCode> {
    s.ent
        .prerequis_declarer(se.etablissement_id, se.user_id, &se.role, &code, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn etape(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<CocherEtape>,
) -> Res<StatusCode> {
    s.ent
        .etape_cocher(se.etablissement_id, se.user_id, &se.role, &code, b.faite)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn essai_avis(State(s): State<AppState>, se: EntSession) -> Res<Json<TestAvis>> {
    s.ent
        .test_avis_envoyer(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn essai_avis_reponse(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CocherEtape>,
) -> Res<StatusCode> {
    s.ent
        .test_avis_confirmer(se.etablissement_id, se.user_id, id, b.faite)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn journal(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<LigneJournalMes>>> {
    s.ent
        .mise_en_service_journal(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// Portes, prérequis, étapes et journal, à imprimer ou à remettre au délégué à la protection des données (MSE-139).
async fn dossier_pdf(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let octets = s
        .ent
        .mise_en_service_dossier_pdf(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    let mut r = secret(octets, "application/pdf");
    r.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("inline; filename=\"mise-en-service.pdf\""),
    );
    Ok(r)
}

async fn modules(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ModuleVue>>> {
    s.ent
        .modules_lister(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn module_regler(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<ReglerModule>,
) -> Res<StatusCode> {
    s.ent
        .module_regler(se.etablissement_id, se.user_id, &se.role, &code, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn activation(State(s): State<AppState>, se: EntSession) -> Res<Json<SuiviActivation>> {
    s.ent
        .activation_suivi(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct Recherche {
    #[serde(default)]
    q: String,
}

async fn guichet(
    State(s): State<AppState>,
    se: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<CompteGuichet>>> {
    s.ent
        .guichet_chercher(se.etablissement_id, se.user_id, &se.role, &r.q)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn guichet_activer(
    State(s): State<AppState>,
    se: EntSession,
    Path(compte): Path<Uuid>,
    Json(b): Json<ActiverGuichet>,
) -> Res<Response> {
    let lien = s
        .ent
        .guichet_activer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            compte,
            &b,
            &base_url_publique(),
        )
        .await
        .map_err(map_db)?;
    let corps = serde_json::to_vec(&lien).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Erreur interne.".to_string(),
        )
    })?;
    Ok(secret(corps, "application/json"))
}

async fn contrat(State(s): State<AppState>, se: EntSession) -> Res<Json<ContratVue>> {
    s.ent
        .contrat_plateforme_lire(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn facture_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let (nom, octets) = s
        .ent
        .facture_abonnement_pdf(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    let mut r = secret(octets, "application/pdf");
    // Le nom ne contient que le numéro de la facture (`SCO-2027-0012.pdf`).
    if let Ok(v) = HeaderValue::from_str(&format!("inline; filename=\"{nom}\"")) {
        r.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(r)
}

/// Réponse qui ne doit rester nulle part : lien d'activation, facture.
pub(crate) fn secret(octets: Vec<u8>, type_contenu: &'static str) -> Response {
    let mut r = Response::new(Body::from(octets));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(type_contenu));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    r
}
