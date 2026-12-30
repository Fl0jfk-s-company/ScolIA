//! Routes du socle 4 : demandes de changement des familles (lot A7), assurance scolaire et identifiants des
//! responsables (lot A10). L'établissement et l'acteur viennent de la session ; les droits sont vérifiés dans
//! `ent-db`. Les réponses portent des coordonnées : jamais gardées dans un cache. **Aucune route sans session.**

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::dossier_suivi::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/dossier/demandes-famille/mes",
            get(mes_demandes).post(deposer),
        )
        .route("/dossier/demandes-famille/mes/{id}/retirer", post(retirer))
        .route("/dossier/demandes-famille", get(file))
        .route("/dossier/demandes-famille/{id}/decision", post(decider))
        .route(
            "/dossier/eleves/{id}/assurances",
            get(assurances).post(enregistrer_assurance),
        )
        .route(
            "/dossier/personnes/{id}/identifiants",
            get(identifiants).post(ajouter_identifiant),
        )
        .route(
            "/dossier/identifiants/{id}/revoquer",
            post(revoquer_identifiant),
        )
}

fn sans_cache<T: serde::Serialize>(j: T) -> axum::response::Response {
    let mut r = Json(j).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn mes_demandes(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let l = s
        .ent
        .mes_demandes_famille(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn deposer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemandeFamilleBody>,
) -> Res<StatusCode> {
    s.ent
        .deposer_demande_famille(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .retirer_demande_famille(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn file(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let l = s
        .ent
        .file_demandes_famille(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<StatusCode> {
    s.ent
        .decider_demande_famille(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.accepter,
            b.motif.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn assurances(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let l = s
        .ent
        .assurances_eleve_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn enregistrer_assurance(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AssuranceBody>,
) -> Res<StatusCode> {
    s.ent
        .enregistrer_assurance_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn identifiants(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let l = s
        .ent
        .identifiants_personne_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn ajouter_identifiant(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<IdentifiantPersonneBody>,
) -> Res<StatusCode> {
    s.ent
        .ajouter_identifiant_personne_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn revoquer_identifiant(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .revoquer_identifiant_personne_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
