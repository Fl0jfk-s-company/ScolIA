//! Routes de RH13a (socle 49) : règles des natures d'absence, relevés d'IJSS, simulation du maintien légal.
//!
//! L'autorité est `ent-db` (`paie_rh13a.rs`) : droits `paie.calculer` et `paie.bulletins.lire`, jamais pour sa propre paie (R-RH41),
//! valeurs du maintien lues au référentiel validé. **Aucun contrôle de rôle codé en dur ici.** Données de paie : jamais en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh13a::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/regles-absences", get(regles))
        .route("/paie/regles-absences/{nature}", put(definir_regle))
        .route("/rh/salaries/{id}/ijss", get(ijss).post(saisir_ijss))
        .route("/rh/ijss/{id}/percue", post(ijss_percue))
        .route("/paie/maintien/simulation", post(simuler))
        .route("/rh/salaries/{id}/arrets", get(arrets).post(declarer_arret))
        .route("/rh/arrets/{id}/annuler", post(annuler_arret))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /paie/regles-absences` (`paie.bulletins.lire`).
async fn regles(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<RegleAbsenceDto>>> {
    st.ent
        .paie_regles_absence_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `PUT /paie/regles-absences/{nature}` (`paie.calculer`).
async fn definir_regle(
    State(st): State<AppState>,
    s: EntSession,
    Path(nature): Path<String>,
    Json(b): Json<DefinirRegleBody>,
) -> Res<Json<RegleAbsenceDto>> {
    st.ent
        .paie_definir_regle_absence_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &nature,
            &b,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/salaries/{id}/ijss` (`paie.bulletins.lire`).
async fn ijss(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<IjssDto>>> {
    st.ent
        .paie_ijss_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/ijss` (`paie.calculer`).
async fn saisir_ijss(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SaisirIjssBody>,
) -> Res<Json<IjssDto>> {
    st.ent
        .paie_ijss_saisir_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/ijss/{id}/percue` (`paie.calculer`) : réception des IJSS d'un relevé subrogé.
async fn ijss_percue(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<IjssPercueBody>,
) -> Res<Json<IjssDto>> {
    st.ent
        .paie_ijss_percue_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/maintien/simulation` (`paie.calculer`) : maintien légal d'un mois d'arrêt, sans effet.
async fn simuler(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SimulerMaintienBody>,
) -> Res<Json<MaintienDto>> {
    st.ent
        .paie_maintien_simuler_a(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/salaries/{id}/arrets` (`paie.bulletins.lire`).
async fn arrets(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ArretDto>>> {
    st.ent
        .paie_arrets_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/salaries/{id}/arrets` (`paie.calculer`) : déclare un arrêt (dates et origine, aucune donnée médicale).
async fn declarer_arret(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeclarerArretBody>,
) -> Res<Json<ArretDto>> {
    st.ent
        .paie_arret_declarer_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/arrets/{id}/annuler` (`paie.calculer`).
async fn annuler_arret(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ArretDto>> {
    st.ent
        .paie_arret_annuler_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
