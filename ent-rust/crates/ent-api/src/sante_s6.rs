//! Routes du lot S6 (N-1) du socle 34 (santé) : statut vaccinal d'admission (SAN-250, 251).
//!
//! L'autorité est `ent-db` (`sante_s6.rs`). **Aucun contrôle de rôle codé en dur ici.** Fermées en N-0, `no-store`.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use ent_db::sante_s6::{AdmissionEleve, EcheanceVue, EnregistrerAdmission};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sante/vaccination/echeances", get(echeances))
        .route(
            "/sante/vaccination/eleves/{id}",
            get(statut).put(enregistrer),
        )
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

async fn echeances(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EcheanceVue>>> {
    json(
        st.ent
            .sante_vaccination_echeances_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn statut(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AdmissionEleve>> {
    json(
        st.ent
            .sante_vaccination_admission_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<EnregistrerAdmission>,
) -> Res<Json<AdmissionEleve>> {
    json(
        st.ent
            .sante_vaccination_admission_enregistrer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e,
            )
            .await,
    )
}
