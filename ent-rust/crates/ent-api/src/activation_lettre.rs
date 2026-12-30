//! Socle 28, lot MS6 : lettres d'activation imprimées et séances en classe (`/mise-en-service/lettres`, `/mise-en-service/seances`).
//!
//! **Routes publiques** (sans session) : `/activation/lettre…`. Le code de la lettre voyage dans le corps, jamais dans l'adresse ;
//! l'établissement vient de l'adresse (D-012) ; débit borné dans `anti_abus.rs` ; réponses jamais mises en cache.
//! L'autorité est `ent-db/src/activation_lettre.rs`.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_types::activation_lettre::*;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::mise_en_service::secret;
use crate::routes::{base_url_publique, map_db};
use crate::tenant::TenantHote;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Public.
        .route("/activation/lettre", post(saisir))
        .route("/activation/lettre/confirmer", post(confirmer))
        // Équipe.
        .route("/mise-en-service/lettres", get(lettres).post(imprimer))
        .route("/mise-en-service/seances", get(seances).post(seance_ouvrir))
        .route("/mise-en-service/seances/{id}", delete(seance_fermer))
}

/// Un code ou un jeton ne reste nulle part.
fn discret<T: Serialize>(v: &T) -> Res<Response> {
    serde_json::to_vec(v)
        .map(|o| secret(o, "application/json"))
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Erreur interne.".to_string(),
            )
        })
}

async fn saisir(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<SaisirLettre>,
) -> Res<Response> {
    let etab = t.etablissement_effectif(b.etablissement_id)?;
    discret(&s.ent.lettre_saisir(etab, &b).await.map_err(map_db)?)
}

async fn confirmer(
    State(s): State<AppState>,
    t: TenantHote,
    Json(b): Json<ConfirmerLettre>,
) -> Res<Response> {
    let etab = t.etablissement_effectif(b.etablissement_id)?;
    discret(&s.ent.lettre_confirmer(etab, &b).await.map_err(map_db)?)
}

async fn lettres(State(s): State<AppState>, se: EntSession) -> Res<Json<LettresVue>> {
    s.ent
        .lettres_vue(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn imprimer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ImprimerLettres>,
) -> Res<Response> {
    let (octets, _) = s
        .ent
        .lettres_imprimer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b,
            &base_url_publique(),
        )
        .await
        .map_err(map_db)?;
    let mut r = secret(octets, "application/pdf");
    r.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"lettres-activation.pdf\""),
    );
    Ok(r)
}

async fn seances(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ClasseSeance>>> {
    s.ent
        .seances_activation(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn seance_ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<OuvrirSeance>,
) -> Res<Response> {
    discret(
        &s.ent
            .seance_activation_ouvrir(se.etablissement_id, se.user_id, &se.role, b.classe_id)
            .await
            .map_err(map_db)?,
    )
}

async fn seance_fermer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .seance_activation_fermer(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
