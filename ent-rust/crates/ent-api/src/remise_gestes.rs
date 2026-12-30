//! Routes du socle 4, lot A5 : procuration temporaire (ADM-83), carte de retrait (ADM-92) et fiche de secours (ADM-91).
//! L'établissement et l'acteur viennent de la session ; les droits sont vérifiés dans `ent-db`. Les réponses portent
//! des noms : jamais gardées dans un cache. **Aucune route sans session.**

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::remise_gestes::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/famille/procurations",
            get(mes_procurations).post(demander),
        )
        .route("/famille/procurations/{id}/revoquer", post(revoquer))
        .route("/remise/procurations", get(file))
        .route("/remise/procurations/{id}/decision", post(decider))
        .route("/remise/procurations/{id}/revoquer", post(revoquer))
        .route("/remise/eleves/{id}/cartes", get(cartes).post(emettre))
        .route("/remise/cartes/{id}/revoquer", post(revoquer_carte))
        .route("/accueil/cartes-retrait/verifier", post(verifier))
        .route("/accueil/fiche-secours", get(fiche_secours))
}

fn sans_cache<T: serde::Serialize>(j: T) -> axum::response::Response {
    let mut r = Json(j).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn mes_procurations(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<axum::response::Response> {
    let l = s
        .ent
        .mes_procurations_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn demander(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ProcurationDemandeDto>,
) -> Res<StatusCode> {
    s.ent
        .demander_procuration_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn revoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .revoquer_procuration_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn file(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let l = s
        .ent
        .file_procurations_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ProcurationDecisionDto>,
) -> Res<StatusCode> {
    s.ent
        .decider_procuration_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn cartes(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let c = s
        .ent
        .cartes_retrait_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(c))
}

async fn emettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CarteEmissionDto>,
) -> Res<(StatusCode, axum::response::Response)> {
    let c = s
        .ent
        .emettre_carte_retrait_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, sans_cache(c)))
}

async fn revoquer_carte(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .revoquer_carte_retrait_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST` pour que le code ne paraisse jamais dans une adresse (journaux, historique).
async fn verifier(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CarteVerificationDto>,
) -> Res<axum::response::Response> {
    let c = s
        .ent
        .verifier_carte_retrait_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.code,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(c))
}

async fn fiche_secours(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let pdf = s
        .ent
        .fiche_secours_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"fiche-de-secours.pdf\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        pdf,
    )
        .into_response())
}
