//! Route **publique sans session** du lien d'embauche (socle 49, lot RH2c) : `POST /rh/embauche/ouvrir`.
//!
//! La personne embauchée n'a pas encore de compte : le **jeton de son lien nominatif** fait foi (`établissement.secret`, seule
//! l'empreinte SHA-256 est en base, usage unique, durée limitée, journalisé au nom de l'émetteur). Elle y lit la liste des pièces
//! à fournir pour son contrat. **Même réponse 404 pour tout lien refusé** (mal formé, inconnu, expiré, déjà utilisé, contrat
//! introuvable) : aucun indice sur l'existence du lien. Le jeton est dans le **corps** (jamais dans l'adresse, donc jamais dans un
//! journal d'accès). Réponses `noindex` et `no-store` ; débit limité par IP et par jeton (`anti_abus::regle`).
//! Toute nouvelle route de ce fichier doit rester dans la liste `PUBLIQUES` de la matrice de séparation.

use axum::extract::State;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;

use crate::routes::map_db;
use crate::AppState;

type Res = Result<Response, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new().route("/rh/embauche/ouvrir", post(ouvrir))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OuvrirBody {
    jeton: String,
}

/// Réponse unique de tout refus.
const REFUS: &str = "Lien invalide, expiré ou déjà utilisé.";

fn publique(statut: StatusCode, corps: impl IntoResponse) -> Response {
    let mut r = (statut, corps).into_response();
    let h = r.headers_mut();
    h.insert(
        "x-robots-tag",
        HeaderValue::from_static("noindex, nofollow"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// `POST /rh/embauche/ouvrir` : consomme le lien et rend les pièces à fournir.
async fn ouvrir(State(st): State<AppState>, Json(b): Json<OuvrirBody>) -> Res {
    match st
        .ent
        .rh_ouvrir_lien_embauche_public(b.jeton.trim(), Utc::now())
        .await
    {
        Ok(d) => Ok(publique(StatusCode::OK, Json(d))),
        // Tout refus métier (lien inconnu, expiré, rejoué, contrat absent) : la même réponse, sans détail.
        Err(ent_db::EntDbError::Refus(..)) => Ok(publique(StatusCode::NOT_FOUND, REFUS)),
        Err(e) => Err(map_db(e)),
    }
}
