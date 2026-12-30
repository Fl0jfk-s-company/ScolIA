//! Routes du lot S10 du socle 34 (santé) : messagerie de l'infirmerie (SAN-271, R-S34).
//!
//! L'autorité est `ent-db` (`sante_s10.rs`). **Aucun contrôle de rôle codé en dur ici.** L'avertissement et le lint doux
//! ne portent aucune donnée de santé (texte non conservé) : tout compte connecté.

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::sante_s10::{Avertissement, EtatBoite, TexteAVerifier, Verification};
use ent_db::EntDbError;
use serde::Serialize;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sante/messagerie/avertissement", get(avertissement))
        .route("/sante/messagerie/verifier", post(verifier))
        .route("/sante/messagerie/etat", get(etat))
        .route("/sante/messagerie/aligner", post(aligner))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

async fn avertissement(State(st): State<AppState>, _s: EntSession) -> Json<Avertissement> {
    Json(st.ent.sante_messagerie_avertissement())
}

async fn verifier(
    State(st): State<AppState>,
    _s: EntSession,
    Json(t): Json<TexteAVerifier>,
) -> Res<Json<Verification>> {
    json(st.ent.sante_messagerie_verifier(&t))
}

async fn etat(State(st): State<AppState>, s: EntSession) -> Res<Json<EtatBoite>> {
    json(
        st.ent
            .sante_messagerie_etat_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn aligner(State(st): State<AppState>, s: EntSession) -> Res<Json<EtatBoite>> {
    json(
        st.ent
            .sante_messagerie_aligner_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}
