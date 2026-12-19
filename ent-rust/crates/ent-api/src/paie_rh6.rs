//! Routes du lot RH6b du socle 49 (paie) : tableau des échéances du personnel (RHP-199).
//!
//! L'autorité est `ent-db` (`paie_rh6.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh6::{
    EcheanceFaiteDto, EcheanceSuiviDto, MarquerFaiteBody, RecalculEcheancesDto,
    RecalculerEcheancesBody,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/echeances/tableau", get(tableau))
        .route("/rh/echeances/recalculer", post(recalculer))
        .route("/rh/echeances/{id}/faite", post(faite))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

#[derive(Debug, Deserialize)]
struct Filtre {
    /// Horizon en jours (défaut 60, au plus 730) : ce qui est dépassé ou du jour est toujours listé.
    horizon_jours: Option<i64>,
}

/// `GET /rh/echeances/tableau` (`rh.echeances.lire`) : échéances ouvertes, dépassées d'abord.
async fn tableau(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<EcheanceSuiviDto>>> {
    st.ent
        .rh_tableau_echeances_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            Utc::now().date_naive(),
            f.horizon_jours.unwrap_or(60),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/echeances/recalculer` (`rh.dossier.gerer`) : recalcul, pour l'établissement ou pour un seul salarié.
async fn recalculer(
    State(st): State<AppState>,
    s: EntSession,
    corps: Option<Json<RecalculerEcheancesBody>>,
) -> Res<Json<RecalculEcheancesDto>> {
    let salarie = corps.and_then(|Json(b)| b.salarie_id);
    let maintenant = Utc::now();
    st.ent
        .rh_recalculer_echeances_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            salarie,
            maintenant.date_naive(),
            maintenant,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// `POST /rh/echeances/{id}/faite` (`rh.dossier.gerer`) : marque l'échéance faite, avec sa preuve (définitif).
async fn faite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MarquerFaiteBody>,
) -> Res<Json<EcheanceFaiteDto>> {
    st.ent
        .rh_echeance_faite_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
