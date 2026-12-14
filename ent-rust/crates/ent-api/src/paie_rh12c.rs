//! Routes de RH12c (socle 49) : du mois arrêté au calcul de la paie, et liaison des natures d'absence avec le traitement de paie.
//!
//! L'autorité est `ent-db` (`paie_rh12c.rs`) : droits `paie.calculer` et `paie.bulletins.lire`, période arrêtée exigée, majorations lues
//! au référentiel validé. **Aucun contrôle de rôle codé en dur ici.** Données de paie : jamais mises en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh::CalculPaieDto;
use ent_types::paie_rh12c::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/liaisons-absences", get(liaisons))
        .route("/paie/liaisons-absences/{nature}", put(definir_liaison))
        .route("/paie/periodes/{id}/apercu-calcul", get(apercu))
        .route("/paie/periodes/{id}/calcul", post(calculer))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /paie/liaisons-absences` (`paie.bulletins.lire`).
async fn liaisons(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<LiaisonAbsenceDto>>> {
    st.ent
        .paie_liaisons_absence_a(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `PUT /paie/liaisons-absences/{nature}` (`paie.calculer`) : lie une nature d'absence à un traitement de paie.
async fn definir_liaison(
    State(st): State<AppState>,
    s: EntSession,
    Path(nature): Path<String>,
    Json(b): Json<DefinirLiaisonBody>,
) -> Res<Json<LiaisonAbsenceDto>> {
    st.ent
        .paie_definir_liaison_absence_a(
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

/// `GET /paie/periodes/{id}/apercu-calcul` (`paie.calculer`) : ce qui reste à traiter avant le calcul d'un mois arrêté.
async fn apercu(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ApercuPeriodeDto>> {
    st.ent
        .paie_apercu_periode_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /paie/periodes/{id}/calcul` (`paie.calculer`) : calcule la paie d'un mois arrêté depuis ses variables validées.
async fn calculer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CalculPaieDto>> {
    st.ent
        .paie_calculer_periode_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
