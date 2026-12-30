//! Routes HTTP de DSN de la paie (RH17b/RH17c, RHP-292, RHP-293) (socle 49, paie).
//!
//! L'autorité est `ent-db` : **aucun contrôle de rôle codé en dur ici**. Aucune réponse n'est mise en cache.
//! Il n'existe pas de route qui accepte une empreinte ou des anomalies du client : le serveur produit et contrôle le fichier.

#![allow(clippy::too_many_arguments)]

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_dsn::*;
use ent_types::paie_rh::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/dsn", get(h_dsn_lister_a))
        .route("/paie/dsn/preparation", get(h_dsn_preparer))
        .route("/paie/dsn/parametres", put(h_dsn_parametrer))
        .route("/paie/dsn/salaries", put(h_dsn_salarie))
        .route("/paie/dsn/generation", post(h_dsn_generer))
        .route("/paie/dsn/signalements", post(h_dsn_signaler))
        .route("/paie/dsn/{id}/fichier", get(h_dsn_fichier))
        .route("/paie/dsn/{id}/anomalies", get(h_dsn_anomalies))
        .route("/paie/dsn/{id}/depot", post(h_dsn_deposer_a))
        .route("/paie/dsn/{id}/retours", post(h_dsn_retour_a))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

/// `GET /paie/dsn`
async fn h_dsn_lister_a(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<DsnDto>>> {
    st.ent
        .dsn_lister_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(serde::Deserialize)]
struct Mois {
    employeur_id: Uuid,
    annee: i32,
    mois: i32,
}

/// `GET /paie/dsn/preparation`
async fn h_dsn_preparer(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Mois>,
) -> Res<Json<PreparationDsnDto>> {
    st.ent
        .dsn_preparer_a(s.etablissement_id, s.user_id, &s.role, q.employeur_id, q.annee, q.mois)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `PUT /paie/dsn/parametres`
async fn h_dsn_parametrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ParametresDsnDto>,
) -> Res<StatusCode> {
    st.ent
        .dsn_parametrer_a(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// `PUT /paie/dsn/salaries`
async fn h_dsn_salarie(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SalarieDsnDto>,
) -> Res<StatusCode> {
    st.ent
        .dsn_salarie_saisir_a(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// `POST /paie/dsn/generation`
async fn h_dsn_generer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<GenererDsnBody>,
) -> Res<Json<GenerationDsnDto>> {
    st.ent
        .dsn_generer_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/dsn/signalements`
async fn h_dsn_signaler(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SignalementDsnBody>,
) -> Res<Json<GenerationDsnDto>> {
    st.ent
        .dsn_signaler_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/dsn/{id}/fichier`
async fn h_dsn_fichier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<([(header::HeaderName, String); 2], Vec<u8>)> {
    let (nom, octets) = st
        .ent
        .dsn_fichier_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=iso-8859-1".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{nom}\"")),
        ],
        octets,
    ))
}

/// `GET /paie/dsn/{id}/anomalies`
async fn h_dsn_anomalies(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AnomalieLueDsnDto>>> {
    st.ent
        .dsn_anomalies_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/dsn/{id}/depot`
async fn h_dsn_deposer_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerDsnBody>,
) -> Res<Json<DsnDto>> {
    st.ent
        .dsn_deposer_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/dsn/{id}/retours`
async fn h_dsn_retour_a(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetourDsnBody>,
) -> Res<Json<RetourDsnDto>> {
    let maintenant = Utc::now();
    st.ent
        .dsn_retour_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
