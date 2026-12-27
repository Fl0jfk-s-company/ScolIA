//! Routes du solde de tout compte (socle 49). L'autorité est `ent-db` (`paie_rh_depart.rs`) : droits `paie.calculer` et
//! `paie.bulletins.lire`, jamais pour sa propre paie (R-RH41). **Aucun contrôle de rôle codé en dur ici.** Jamais en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_depart::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/contrats/{id}/solde", post(etablir))
        .route("/paie/salaries/{id}/soldes", get(soldes))
        .route("/paie/soldes/{id}/annuler", post(annuler))
        .route("/paie/soldes/{id}/certificat-travail", get(certificat))
        .route("/paie/soldes/{id}/recu", get(recu))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `POST /paie/contrats/{id}/solde` (`paie.calculer`).
async fn etablir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EtablirSoldeBody>,
) -> Res<Json<SoldeSortieDto>> {
    st.ent
        .paie_solde_etablir_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /paie/salaries/{id}/soldes` (`paie.bulletins.lire`).
async fn soldes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SoldeSortieDto>>> {
    st.ent
        .paie_soldes_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/soldes/{id}/annuler` (`paie.calculer`).
async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .paie_solde_annuler_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

fn pdf(octets: Vec<u8>, nom: &'static str) -> axum::response::Response {
    let mut r = axum::response::Response::new(axum::body::Body::from(octets));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/pdf"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_static(nom),
    );
    r
}

/// `GET /paie/soldes/{id}/certificat-travail` (`paie.calculer`) : PDF.
async fn certificat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let o = st
        .ent
        .paie_certificat_travail_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(pdf(o, "attachment; filename=\"certificat-de-travail.pdf\""))
}

/// `GET /paie/soldes/{id}/recu` (`paie.calculer`) : le reçu pour solde de tout compte, PDF.
async fn recu(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let o = st
        .ent
        .paie_recu_solde_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(pdf(
        o,
        "attachment; filename=\"recu-solde-de-tout-compte.pdf\"",
    ))
}
