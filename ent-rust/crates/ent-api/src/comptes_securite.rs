//! Sécurité de son propre compte (socle 1, lots A8 et A9) : codes de secours et confirmation d'une action par passkey.
//! Chaque route n'agit que sur le compte de la session.

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::EntSession;
use crate::routes::{map_compte_sensible, map_db};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/codes-secours", get(etat_codes).post(creer_codes))
        .route("/auth/passkey/confirmer/start", post(confirmer_debut))
        .route("/auth/passkey/confirmer/finish", post(confirmer_fin))
}

fn refus(e: ent_db::EntDbError) -> (StatusCode, String) {
    match e {
        ent_db::EntDbError::Passkey(_) => (
            StatusCode::FORBIDDEN,
            "La passkey n'a pas été reconnue.".into(),
        ),
        e => map_compte_sensible(&e).unwrap_or_else(|| map_db(e)),
    }
}

/// Corps de `…/{id}/confirmer` d'une alerte déjà partie : mot de passe actuel ou preuve de passkey.
#[derive(Deserialize)]
pub(crate) struct ConfirmerAlerteBody {
    #[serde(default)]
    pub(crate) confirmation: Option<String>,
}

pub(crate) fn reponse_confirmation(confirmee: bool) -> Res<StatusCode> {
    if confirmee {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((
            StatusCode::FORBIDDEN,
            "Non confirmé : l'alerte est bien partie.".into(),
        ))
    }
}

#[derive(Serialize)]
struct EtatCodesDto {
    restants: i64,
    crees_le: Option<DateTime<Utc>>,
}

async fn etat_codes(State(s): State<AppState>, se: EntSession) -> Res<Json<EtatCodesDto>> {
    let e = s.ent.codes_secours_etat(se.user_id).await.map_err(map_db)?;
    Ok(Json(EtatCodesDto {
        restants: e.restants,
        crees_le: e.crees_le,
    }))
}

#[derive(Deserialize)]
struct CreerCodesBody {
    /// Mot de passe actuel, ou preuve rendue par `/auth/passkey/confirmer/finish`.
    #[serde(default)]
    current_password: String,
}

/// Les codes ne sont rendus qu'ici, une seule fois.
#[derive(Serialize)]
struct CodesCreesDto {
    codes: Vec<String>,
}

async fn creer_codes(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerCodesBody>,
) -> Res<(
    StatusCode,
    [(axum::http::HeaderName, &'static str); 1],
    Json<CodesCreesDto>,
)> {
    let codes = s
        .ent
        .codes_secours_creer(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.current_password,
        )
        .await
        .map_err(refus)?;
    Ok((
        StatusCode::CREATED,
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(CodesCreesDto { codes }),
    ))
}

#[derive(Serialize)]
struct DefiDto {
    token: String,
    options: serde_json::Value,
    expires_at: DateTime<Utc>,
}

async fn confirmer_debut(State(s): State<AppState>, se: EntSession) -> Res<Json<DefiDto>> {
    let (token, options, expires_at) = s
        .ent
        .passkey_confirmer_debut(se.etablissement_id, se.user_id)
        .await
        .map_err(refus)?;
    Ok(Json(DefiDto {
        token,
        options,
        expires_at,
    }))
}

#[derive(Deserialize)]
struct ConfirmerBody {
    token: String,
    credential: serde_json::Value,
}

#[derive(Serialize)]
struct PreuveDto {
    /// À envoyer à la place du mot de passe actuel. Valable 5 minutes, une seule fois.
    preuve: String,
}

async fn confirmer_fin(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ConfirmerBody>,
) -> Res<Json<PreuveDto>> {
    let credential = serde_json::from_value(b.credential).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            "La réponse de la passkey est illisible.".to_string(),
        )
    })?;
    let preuve = s
        .ent
        .passkey_confirmer_fin(se.etablissement_id, se.user_id, &b.token, &credential)
        .await
        .map_err(refus)?;
    Ok(Json(PreuveDto { preuve }))
}
